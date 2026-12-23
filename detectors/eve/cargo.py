"""Find matching horizontal tracks above and below the inventory text."""
from collections import defaultdict

import numpy as np

from runner import field, integer, runs, serve

SPEC = dict(
    name="EVE Cargo", version="0.1.1",
    description="框选完整容量条，保留数字上下的纯色背景和左右端点",
    parameters=[
        integer("warning", "预警百分比", 90, 1, 100),
        integer("critical", "严重百分比", 98, 1, 100),
        integer("empty", "未填充底色灰度", 6, 0, 255),
        integer("tolerance", "底色容差", 1, 0, 10),
        integer("blue", "填充色蓝红差下限", 16, 1, 100),
    ],
    metrics=[
        field("ratio", "已用容量", "progress", min=0, max=100, unit="%"),
        field("state", "仓库", "status"),
    ],
)


SPEC["metrics_v2"] = [
    SPEC["metrics"][0],
    field("state", "仓库", "status", states=[
        dict(id="normal", label="正常", icon="play"),
        dict(id="near", label="接近满仓", icon="warning"),
        dict(id="full", label="满仓", icon="stop"),
        dict(id="covered", label="疑似遮挡", icon="warning"),
    ]),
]


def analyze(rgb, warning=90, critical=98, empty=6, tolerance=1, blue=16, reference=None):
    if warning > critical:
        return {}, "unknown"
    r, g, b = rgb.transpose(2, 0, 1)
    filled = (b-r >= blue) & (g > r) & (b >= g) & (b < 155)
    vacant = (np.abs(rgb-empty) <= tolerance).all(axis=2)
    # Resampling blends a few boundary pixels into neither color.
    for gap in (1, 2, 3):
        bridge = filled[:, :-gap-1] & vacant[:, gap+1:]
        for offset in range(1, gap+1):
            region = vacant[:, offset:offset+bridge.shape[1]]
            region |= bridge & ~filled[:, offset:offset+bridge.shape[1]]
    tracks = defaultdict(list)
    for y, row in enumerate(filled | vacant):
        for start, end in runs(row):
            if end-start < 40:
                continue
            line = filled[y, start:end]
            n = int(line.sum())
            if not line[n:].any():
                tracks[int(start), int(end), n].append(y)
    # A previously visible track may split or shrink behind another panel.
    bounds = reference.get("bounds") if reference is not None else None
    covered = (dict(state="疑似遮挡"), "warning")
    if not tracks:
        return covered if bounds and np.ptp(rgb) > 30 else ({}, "unknown")
    # Text can split rows into shorter segments. Prefer a repeated full-width run.
    candidates = [k for k, rows in tracks.items()
                  if len(rows) >= 3 and rows[-1]-rows[0] >= 7]
    if not candidates:
        return covered if bounds else ({}, "unknown")
    start, end, n = max(candidates, key=lambda k: (k[1]-k[0], len(tracks[k])))
    if bounds and (abs(start-bounds[0]) > 3 or abs(end-bounds[1]) > 3):
        return covered
    if any((a, z) != (start, end) and z-a >= .9*(end-start)
           and not (start <= a and z <= end) for a, z, _ in candidates):
        return {}, "unknown"
    # Require a visible label, so a blank black frame cannot imply an empty hold.
    rows = tracks[start, end, n]
    bright = rgb[rows[0]:rows[-1], start:end].min(axis=2) > 130
    if bright.sum() < 12 or bright.mean() > .35:
        return covered if bounds and np.ptp(rgb) > 30 else ({}, "unknown")
    if reference is not None and not bounds:
        reference["bounds"] = (start, end)
    # Approximate a truncated pixel count by the midpoint of its bin.
    ratio = round(100*(n + (0.5 if 0 < n < end-start else 0))/(end-start), 1)
    severity = "critical" if ratio >= critical else "warning" if ratio >= warning else "normal"
    label = "满仓" if n == end-start else "接近满仓" if severity != "normal" else "正常"
    return dict(ratio=ratio, state=label), severity


if __name__ == "__main__":
    serve(SPEC, analyze)
