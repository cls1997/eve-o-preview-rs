"""Shared v1 stdio transport. Bounded in-memory ROI references only."""
from collections import OrderedDict
import base64
import io
import json
import sys

import numpy as np
from PIL import Image


def field(key, label, kind, **kwargs):
    return dict(id=key, label=label, type=kind, **kwargs)


def integer(key, label, default, low, high, scope="overridable"):
    return field(key, label, "integer", default=default, min=low, max=high, scope=scope)


def runs(mask):
    edges = np.flatnonzero(np.diff(mask, prepend=False, append=False))
    return edges.reshape(-1, 2)


def decode(image):
    size = image["width"], image["height"]
    if image["format"] != "png_base64" or not all(0 < n <= 4096 for n in size):
        raise ValueError("invalid ROI")
    raw = base64.b64decode(image["data"], validate=True)
    with Image.open(io.BytesIO(raw), formats=["PNG"]) as im:
        if im.size != size or im.width * im.height > 2_000_000:
            raise ValueError("invalid dimensions")
        return np.asarray(im.convert("RGB"), dtype=np.int16)


def handle(req, spec, analyze, references=None):
    rid = req["request_id"]
    if req["type"] == "describe" and req["protocol_version"] == 1:
        return dict({"version": "0.1.0", **spec}, type="description", protocol_version=1,
                    request_id=rid)
    if req["type"] != "detect":
        raise ValueError("unsupported request")
    params = {f["id"]: f["default"] for f in spec["parameters"]}
    params.update(req["params"])
    for f in spec["parameters"]:
        v = params[f["id"]]
        if f.get("editor") == "circles" and isinstance(v, str):
            continue
        if type(v) is not int or not f["min"] <= v <= f["max"]:
            raise ValueError(f["id"])
    if spec.get("calibration"):
        params["debug"] = req.get("debug", False)
    rgb = decode(req["image"])
    if references is not None and req.get("roi_id"):
        key = (req["roi_id"], rgb.shape)
        params["reference"] = references.setdefault(key, {})
        references.move_to_end(key)
        if len(references) > 256:
            references.popitem(last=False)
    values, severity = analyze(rgb, **params)
    metrics = []
    for m in spec["metrics"]:
        value = values.get(m["id"], "" if m["type"] == "status" else 0)
        level = severity if m["id"] in values else "unknown"
        metrics.append(dict(id=m["id"], value=value, severity=level,
                            confidence=0 if level == "unknown" else 1))
    result = dict(type="result", status="ok", request_id=rid, metrics=metrics)
    for key in ("calibration", "suggestion"):
        if key in values:
            result[key] = values[key]
    return result


def serve(spec, analyze):
    references = OrderedDict()
    for line in sys.stdin.buffer:
        rid = None
        try:
            req = json.loads(line)
            if not isinstance(req, dict):
                raise ValueError("expected object")
            rid = req.get("request_id")
            result = handle(req, spec, analyze, references)
        except (ValueError, KeyError, TypeError, OSError, Image.DecompressionBombError) as exc:
            result = dict(type="result", request_id=rid, status="error", error=str(exc))
        print(json.dumps(result, allow_nan=False), flush=True)
