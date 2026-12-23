"""Protocol v1/v2 example. Never log images or diagnostics to stdout."""
import base64
import json
import random
import struct
import sys
import time
import zlib

MODES = ["fixed", "dynamic", "random", "pulse", "multiple", "slow",
         "invalid_json", "wrong_id", "crash", "uncertain"]


def field(key, label, kind, **kw):
    return dict(id=key, label=label, type=kind, **kw)


DESCRIPTION = dict(
    type="description", protocol_version=1, name="Mock Detector",
    version="0.2.0", description="模拟指标与异常，不识别游戏内容",
    parameters=[
        field("mode", "模拟场景", "enum", scope="shared", options=MODES, default="dynamic"),
        field("label", "状态文字", "string", scope="local", default="运行中"),
        field("ratio", "固定进度", "number", min=0, max=100, default=65),
        field("delay", "延迟 ms", "integer", min=0, max=60000, default=3000),
        field("flag", "标记", "boolean", default=True),
    ],
    metrics=[
        field("indicator", "状态", "status"),
        field("ratio", "进度", "progress", min=0, max=100, unit="%"),
        field("width", "图宽", "number", unit="px"),
        field("mode", "场景", "text"),
        field("flag", "标记", "boolean"),
    ],
)


V2 = dict(DESCRIPTION, protocol_version=2, metrics=[
    field("indicator", "状态", "status", states=[
        dict(id="normal", label="运行中", icon="play"),
        dict(id="warning", label="等待", icon="pause"),
        dict(id="critical", label="异常", icon="warning"),
    ]),
    *DESCRIPTION["metrics"][1:],
    field("active", "运行数", "counter", min=0, max=5),
    field("modules", "矿枪", "segments", mode="individual", max_segments=5),
    field("slots", "数量", "segments", mode="count", max_segments=5),
    field("remaining", "剩余", "eta"),
])


def validate_image(image):
    raw = base64.b64decode(image["data"], validate=True)
    if image["format"] != "png_base64" or raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("expected PNG")
    if raw[12:16] != b"IHDR" or len(raw) < 45:
        raise ValueError("missing IHDR")
    w, h = struct.unpack(">II", raw[16:24])
    if not w or not h or (w, h) != (image["width"], image["height"]):
        raise ValueError("invalid dimensions")
    pos = 8
    pixels = False
    while pos + 12 <= len(raw):
        size, kind = struct.unpack_from(">I4s", raw, pos)
        end = pos + 8 + size
        if end + 4 > len(raw) or zlib.crc32(raw[pos+4:end]) != int.from_bytes(raw[end:end+4]):
            raise ValueError("PNG checksum")
        pixels |= kind == b"IDAT" and size > 0
        pos = end + 4
        if kind == b"IEND" and pixels and pos == len(raw):
            return
    raise ValueError("incomplete PNG")


def handle(req, tick):
    rid = req["request_id"]
    version = req.get("protocol_version", 1)
    if req["type"] == "describe" and 2 in req.get("supported_versions", []):
        version = 2
    if version not in (1, 2):
        raise ValueError("unsupported version")
    spec = V2 if version == 2 else DESCRIPTION
    if req["type"] == "describe":
        return dict(spec, request_id=rid)
    if req["type"] != "detect":
        raise ValueError("unsupported request")
    validate_image(req["image"])
    p = {item["id"]: item["default"] for item in DESCRIPTION["parameters"]}
    p.update(req["params"])
    mode = p["mode"]
    if mode == "crash":
        sys.exit(42)
    if mode == "slow":
        time.sleep(p["delay"] / 1000)
    if mode == "invalid_json":
        return None
    if mode == "wrong_id":
        rid += "-invalid"
    severity = "normal"
    if mode == "random":
        severity = random.choice(["normal", "warning", "critical"])
    if mode == "pulse" and tick % 7 == 0:
        severity = "critical"
    ratio = tick * 7 % 101 if mode == "dynamic" else p["ratio"]
    values = [p["label"] if severity == "normal" else severity,
              ratio, req["image"]["width"], mode, p["flag"]]
    if version == 2:
        values[0] = severity
        slots = [dict(id=str(i), label=f"矿枪 {i}", state="active",
                      severity="normal", confidence=1) for i in range(1, 6)]
        slots[1].update(state="inactive", severity="critical")
        if mode == "multiple":
            slots[3].update(state="unknown", severity="unknown", confidence=0)
        remaining = 135000 if mode == "fixed" else 135000 - req.get("timestamp_ms", 0) % 135001
        values.extend([4, slots, dict(current=4, total=5), remaining])
    metrics = [dict(id=m["id"], value=v, severity=severity,
                    confidence=0.1 if mode == "uncertain" else 0.99)
               for m, v in zip(spec["metrics"], values, strict=True)]
    return dict(type="result", request_id=rid, status="ok", metrics=metrics)


if __name__ == "__main__":
    print("Mock Detector ready", file=sys.stderr, flush=True)
    version = 1
    for tick, line in enumerate(sys.stdin):
        request = {}
        try:
            request = json.loads(line)
            if request["type"] == "detect":
                request["protocol_version"] = version
            result = handle(request, tick)
            if request["type"] == "describe":
                version = result["protocol_version"]
        except (ValueError, KeyError, TypeError) as error:
            result = dict(type="result", request_id=request.get("request_id"),
                          status="error", error=str(error))
        print(json.dumps(result) if result else "{bad", flush=True)
