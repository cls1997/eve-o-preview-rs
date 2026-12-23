"""Locate cyan top/left markers and sample the white cycle arcs clockwise."""
import json
import math

import numpy as np
from PIL import Image, ImageFilter

from runner import field, integer, runs, serve

SPEC = dict(
    name="EVE Mining",
    version="0.3.0",
    description="首次定位后固定采样圆环。单帧测试可微调并保存。",
    calibration="geometry",
    parameters=[
        integer("count", "矿枪数量", 2, 1, 8, scope="local"),
        integer("radius", "初始半径 px（0 自动）", 0, 0, 128),
        field("geometry", "检测圆环", "string", default="", editor="circles", scope="local",
              count_from="count", min_radius=6, max_radius=128, margin=1.055),
        integer("white", "白弧参考亮度", 145, 80, 245),
    ],
    metrics=[
        field("state", "矿枪", "status"),
        field("active", "运行数", "number", min=0, max=8),
    ],
)


SPEC["metrics_v2"] = [
    field("modules", "矿枪", "segments", mode="individual", max_segments=8),
]


def markers(rgb):
    r, g, b = rgb.transpose(2, 0, 1)
    top = (b - r > 48) & (g - r > 38) & (b > 125)
    top |= (b >= 250) & (g >= 220) & (r < 225)
    # Side markers vary in brightness with the background. Match hue and
    # vertical geometry instead of splitting the two states at blue=140.
    left = (b >= 60) & (b >= g) & (g >= .81*b) & (r < .65*b)
    tops = []
    for x, y, length, _ in marker_boxes(top, False):
        # A saturated highlight can split one horizontal tab into two strips.
        for i, (u, v, size, _) in enumerate(tops):
            if abs(x-u) < length*.25 and abs(y-v) < length*.8:
                tops[i] = ((x+u)/2, (y+v)/2, max(size, length), False)
                break
        else:
            tops.append((x, y, length, False))
    yield from tops
    for y, x, length, _ in marker_boxes(left.T, True):
        if not any(abs(x-u) < size and abs(y-v) < size for u, v, size, _ in tops):
            yield x, y, length, True


def marker_boxes(cyan, side):
    for y0, y1 in runs(cyan.any(axis=1)):
        band = cyan[y0:y1]
        for x0, x1 in runs(band.any(axis=0)):
            length = x1-x0
            if not 4 <= length <= 30:
                continue
            for start, end in runs(band[:, x0:x1].mean(axis=1) >= (.5 if side else .6)):
                if 2 <= end-start < length and band[start:end, x0:x1].mean() >= .75:
                    yield (x0+x1-1)/2, y0+(start+end-1)/2, length, side


def arc_visible(gray, x, top, radius, white):
    # Exclude the top marker, bright reflections inside the icon and space outside.
    angles = np.deg2rad(np.arange(12, 350, 3))
    radii = np.linspace(.94, 1.055, 7)[:, None] * radius
    xs = np.rint(x + radii * np.sin(angles)).astype(int)
    ys = np.rint(top + radius - radii * np.cos(angles)).astype(int)
    peak = gray[ys, xs].max(axis=0)
    # White tracks form a narrow ridge. Reject broad bright backgrounds.
    inner_x = np.rint(x + .86*radius*np.sin(angles)).astype(int)
    inner_y = np.rint(top + radius - .86*radius*np.cos(angles)).astype(int)
    outer_x = np.rint(x + 1.13*radius*np.sin(angles)).astype(int)
    outer_y = np.rint(top + radius - 1.13*radius*np.cos(angles)).astype(int)
    outer = gray[outer_y.clip(0, gray.shape[0]-1), outer_x.clip(0, gray.shape[1]-1)]
    contrast = peak - np.maximum(gray[inner_y, inner_x], outer)
    bright = ((peak >= white) & (contrast >= 25)) | (
        (peak >= white*.7) & (contrast >= 45))
    return any(end-start >= 4 for start, end in runs(bright))


def locate(rgb, count, radius):
    result = classify(rgb, sorted(markers(rgb)), count, radius)
    if "circles" in result or min(rgb.shape[:2]) < 16:
        return result
    # Retry localization only. Smoothing the arc itself can erase a short cycle.
    smooth = Image.fromarray(rgb.astype(np.uint8)).filter(ImageFilter.GaussianBlur(.8))
    points = sorted(markers(np.asarray(smooth, dtype=np.int16)))
    return classify(rgb, points, count, radius)


def classify(rgb, points, count, radius):
    h, w = rgb.shape[:2]
    # A crop may include the top tab of the next row or the left tab
    # of the next column. Exclude only tabs whose module cannot fit,
    # using a conservative radius below the nominal 3.5 tab lengths.
    if len(points) > count:
        def fits(point):
            x, y, size, side = point
            r = radius or 2*size
            cx, cy = (x+r, y) if side else (x, y+r)
            return r <= cx < w-r and r <= cy < h-r

        points = [p for p in points if fits(p)]
    if len(points) > count:
        # Discard tiny reflections only when a full set of larger tabs exists.
        largest = max(p[2] for p in points)
        points = [p for p in points if p[2]*1.5 >= largest]
    if len(points) != count:
        return {"state": f"有效标记 {len(points)} 个，设置 {count} 把"}
    xs, ys, widths, sides = np.array(points).T
    if max(widths) > min(widths)*1.5:
        return {"state": "标记尺寸不一致"}
    if count > 1:
        # Left markers sit one radius before the center, top markers directly above.
        estimate = np.median(np.diff(xs) / (54/21 - np.diff(sides)))
    else:
        estimate = widths[0]*3.5
    rad = radius or estimate
    xs += sides * rad
    ys -= sides * rad
    if (np.ptp(ys) > max(widths) or np.any(np.diff(xs) < 2*rad)
            or (count > 2 and np.ptp(np.diff(xs)) > .3*rad)):
        return {"state": "标记未在同一排或间距不一致"}
    if (rad < 6 or xs[0] < rad*1.06 or xs[-1]+rad*1.06 > w-1
            or min(ys) < rad*.06 or max(ys)+rad*2.06 > h-1):
        return {"state": "外圈超出选区或半径不匹配"}
    return dict(width=w, height=h, circles=[
        [round(float(x), 2), round(float(y+rad), 2), round(float(rad), 2)]
        for x, y in zip(xs, ys)])


def analyze(rgb, count=2, radius=0, white=145, geometry="", debug=False, reference=None):
    h, w = rgb.shape[:2]
    suggestion = locate(rgb, count, radius) if not geometry or debug else {}
    if not geometry and "circles" not in suggestion:
        return suggestion, "unknown"
    extra = {"suggestion": suggestion} if debug else {}
    try:
        layout = json.loads(geometry) if geometry else suggestion
        if (layout["width"], layout["height"]) != (w, h):
            raise ValueError
        circles = layout["circles"]
        if not isinstance(circles, list) or len(circles) != count:
            raise ValueError
        for x, y, rad in circles:
            if (not all(type(v) in (float, int) and math.isfinite(v) for v in (x,y,rad))
                    or not 6 <= rad <= 128 or min(x, y, w-1-x, h-1-y) < 1.055*rad):
                raise ValueError
    except (ValueError, TypeError, KeyError, OverflowError):
        return dict(extra, state="圆环、数量或选区尺寸不匹配，请重新定位"), "unknown"
    extra["calibration"] = layout
    gray = rgb.min(axis=2)
    # Ignore the changing outer cycle arc. Sample a fixed inner disk per module.
    axis = np.linspace(-.8, .8, 17)
    dy, dx = np.meshgrid(axis, axis, indexing="ij")
    disk = np.hypot(dx, dy) <= .8
    signature = []
    blank = np.ptp(gray) < 50
    flags = []
    for x, y, rad in circles:
        cx, cy, half = round(x), round(y), round(.5*rad)
        core = gray[cy-half:cy+half, cx-half:cx+half]
        icon = gray[np.rint(y+dy[disk]*rad).astype(int), np.rint(x+dx[disk]*rad).astype(int)]
        signature.append(icon)
        if blank:
            return dict(extra, state="图标中心对比度不足"), "unknown"
        if (np.mean(core >= 100) < .08 or np.ptp(icon) < 35
                or core.max() < 100 or np.ptp(core) < 50):
            flags.append(None)
        else:
            flags.append(arc_visible(gray, x, y-rad, rad, white))
    if reference is not None:
        key = json.dumps(circles)
        sample = np.stack(signature)
        if reference.get("geometry") == key:
            # Subtract the global brightness shift before comparing icon structure.
            diff = sample - reference["icons"]
            diff = diff - np.median(diff, axis=1, keepdims=True)
            for i in np.flatnonzero(np.mean(np.abs(diff) > 45, axis=1) > .24):
                flags[i] = None
        elif None not in flags:
            reference.update(geometry=key, icons=sample)
    if all(flag is None for flag in flags):
        return dict(extra, state="疑似遮挡"), "warning"
    extra["modules"] = [
        dict(id=str(i), label=f"矿枪 {i}",
             state="unknown" if on is None else "active" if on else "inactive",
             confidence=0 if on is None else 1,
             severity="unknown" if on is None else "normal" if on else "critical")
        for i, on in enumerate(flags, 1)
    ]
    if None in flags:
        return dict(extra, state="疑似遮挡"), "warning"
    active = sum(flags)
    if active == count:
        return dict(extra, state="全部运行", active=active), "normal"
    if not active:
        return dict(extra, state="全部停转", active=0), "critical"
    stopped = "、".join(str(i) for i, on in enumerate(flags, 1) if not on)
    return dict(extra, state=f"第{stopped}把停转", active=active), "warning"


if __name__ == "__main__":
    serve(SPEC, analyze)
