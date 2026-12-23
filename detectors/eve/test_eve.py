import base64
import io
import json
import unittest
from unittest.mock import patch

import numpy as np
from PIL import Image

import cargo
import mining
import runner


def modules(active):
    a = np.full((60, 108, 3), 50, dtype=np.int16)
    y, x = np.indices(a.shape[:2])
    for i, on in enumerate(active):
        cx = 27 + i*54
        a[8:11, cx-3:cx+3] = [120, 200, 225]
        distance = np.hypot(x-cx, y-30)
        a[distance < 12] = 240
        if on:
            a[(abs(distance-21) < 1) & (x > cx+5)] = 200
    return a


def bar(n, width=156):
    a = np.full((24, width+20, 3), 10, dtype=np.int16)
    a[1:23, 10:10+n] = [31, 54, 63]
    a[1:23, 10+n:10+width] = 6
    a[7:17, 16:100:4] = 200
    return a


class TestEve(unittest.TestCase):
    def test_fixed_without_markers(self):
        first, _ = mining.analyze(modules([True, True]))
        geometry = json.dumps(first["calibration"])
        for flags in [(True, False), (False, False), (True, True)]:
            a = modules(flags)
            a[8:11] = 50
            with patch.object(mining, "markers", side_effect=AssertionError):
                result, _ = mining.analyze(a, geometry=geometry)
            self.assertEqual(result["active"], sum(flags))
        self.assertEqual(mining.analyze(a[:, :-1], geometry=geometry)[1], "unknown")
        self.assertEqual(mining.analyze(a, count=1, geometry=geometry)[1], "unknown")
        self.assertEqual(mining.analyze(a*0, geometry=geometry)[1], "unknown")

    def test_manual_geometry_debug(self):
        a = modules([True, False])
        layout = dict(width=108, height=60, circles=[[27, 30, 21], [81, 30, 20.5]])
        result, _ = mining.analyze(a, geometry=json.dumps(layout), debug=True)
        self.assertEqual(result["calibration"], layout)
        self.assertNotEqual(result["suggestion"], layout)
        layout["circles"][0][0] = -5
        self.assertEqual(mining.analyze(a, geometry=json.dumps(layout))[1], "unknown")

    def test_next_row_visible_at_bottom(self):
        for flags in [(True, True), (True, False), (False, False)]:
            a = np.full((55, 144, 3), 50, dtype=np.int16)
            a[:, 16:124] = modules(flags)[2:57]
            for i, on in enumerate(flags):
                if not on:
                    cx = 43 + i*54
                    a[6:9, cx-3:cx+3] = 50
                    a[25:31, cx-22:cx-19] = [64, 103, 115]
            a[52:55, 67:73] = [120, 200, 225]
            self.assertEqual(len(list(mining.markers(a))), 3)
            self.assertEqual(mining.analyze(a)[0]["active"], sum(flags))

    def test_extra_complete_module_stays_unknown(self):
        a = np.tile(modules([True, True]), (1, 2, 1))[:, :162]
        data, severity = mining.analyze(a)
        self.assertEqual(severity, "unknown")
        self.assertIn("3", data["state"])

    def test_stopped_with_variable_brightness(self):
        a = modules([False, False])
        a[8:11] = 50
        for cx in (27, 81):
            a[27:33, cx-22:cx-19] = [64, 103, 115]
        for gain in (.65, 1, 1.25, 1.5):
            frame = np.clip(a*gain, 0, 255).astype(np.int16)
            self.assertEqual(mining.analyze(frame)[1], "critical")
        noisy = a + np.random.default_rng(123).normal(0, 6, a.shape)
        self.assertEqual(mining.analyze(noisy.astype(np.int16))[1], "critical")

    def test_dim_arc(self):
        a = (modules([True, False])*.65).astype(np.int16)
        self.assertEqual(mining.analyze(a)[0]["active"], 1)

    def test_side_markers(self):
        for flags in [(False, False), (True, False), (False, True)]:
            a = modules(flags)
            for i, on in enumerate(flags):
                if not on:
                    cx = 27 + 54*i
                    a[8:11, cx-3:cx+3] = 50
                    a[27:33, cx-22:cx-19] = [64, 103, 115]
            data, level = mining.analyze(a)
            self.assertEqual(data["active"], sum(flags))
            self.assertEqual(level, "warning" if any(flags) else "critical")
            if not any(flags):
                self.assertEqual(mining.analyze(a[:, :54], count=1)[1], "critical")
                a[a == 240] = 50
                self.assertEqual(mining.analyze(a)[1], "unknown")

    def test_activity(self):
        for flags in [(True, True), (False, True), (True, False), (False, False)]:
            result, severity = mining.analyze(modules(flags))
            self.assertEqual(result["active"], sum(flags))
            self.assertEqual(severity, ["critical", "warning", "normal"][sum(flags)])
        self.assertEqual(mining.analyze(modules([True]), count=1)[0]["active"], 1)

    def test_missing(self):
        self.assertEqual(mining.analyze(modules([True]))[1], "unknown")
        self.assertEqual(mining.analyze(modules([True, True])[:35])[1], "unknown")
        self.assertEqual(cargo.analyze(np.full((30, 156, 3), 6))[1], "unknown")
        covered = bar(89)
        covered[5:21] = 200
        self.assertEqual(cargo.analyze(covered)[1], "unknown")

    def test_icon_cover_and_recovery(self):
        ref = {}
        original = modules([True, True])
        data, _ = mining.analyze(original, reference=ref)
        geometry = json.dumps(data["calibration"])
        for value in (24, 195):
            covered = original.copy()
            covered[:, 5:31] = value
            result, severity = mining.analyze(covered, geometry=geometry, reference=ref)
            self.assertEqual((result["state"], severity), ("疑似遮挡", "warning"))
            self.assertNotIn("active", result)
        stopped, level = mining.analyze(modules([False, False]), geometry=geometry, reference=ref)
        self.assertEqual((stopped["active"], level), (0, "critical"))
        self.assertEqual(mining.analyze(original, geometry=geometry, reference=ref)[0]["active"], 2)

    def test_truncated_track_cannot_report_full(self):
        ref = {}
        cargo.analyze(bar(120), reference=ref)
        covered = bar(120)
        covered[:, 110:] = 28
        result, severity = cargo.analyze(covered, reference=ref)
        self.assertEqual((result, severity), ({"state":"疑似遮挡"}, "warning"))
        self.assertEqual(cargo.analyze(bar(156), reference=ref)[0]["ratio"], 100)
        self.assertEqual(cargo.analyze(bar(0), reference=ref)[0]["ratio"], 0)

    def test_capacity(self):
        for n, w, expected, severity in [
            (0, 156, 0, "normal"), (89, 156, 57.6, "normal"),
            (141, 157, 90.18, "warning"), (154, 156, 99, "critical"),
            (156, 156, 100, "critical"),
        ]:
            for scale in (.8, 1, 1.25, 1.5):
                im = Image.fromarray(bar(n, w).astype("uint8"))
                im = im.resize(tuple(round(s*scale) for s in im.size))
                result, level = cargo.analyze(np.asarray(im, dtype=np.int16))
                self.assertAlmostEqual(result["ratio"], expected, delta=1)
                self.assertEqual(level, severity)

    def test_local_obstruction(self):
        pixels = modules([True, False])
        data, _ = mining.analyze(pixels)
        geometry = json.dumps(data["calibration"])
        pixels[:, 54:] = 50
        data, level = mining.analyze(pixels, geometry=geometry)
        self.assertEqual(level, "warning")
        self.assertNotIn("active", data)
        self.assertEqual([x["state"] for x in data["modules"]], ["active", "unknown"])

    def test_transport(self):
        for module, pixels in [(mining, modules([True, False])), (cargo, bar(89))]:
            spec = module.SPEC
            hello = runner.handle(dict(type="describe", protocol_version=1, request_id="d"),
                                  spec, module.analyze)
            stream = io.BytesIO()
            im = Image.fromarray(pixels.astype("uint8"))
            im.save(stream, format="PNG")
            image = dict(format="png_base64", width=im.width, height=im.height,
                         data=base64.b64encode(stream.getvalue()).decode())
            req = dict(type="detect", request_id="r", params={}, image=image)
            reply = runner.handle(req, spec, module.analyze)
            self.assertEqual(reply["request_id"], "r")
            self.assertEqual([m["id"] for m in reply["metrics"]],
                             [m["id"] for m in hello["metrics"]])
            blocked = runner.handle(req, spec, lambda *_a, **_kw: ({"state":"疑似遮挡"}, "warning"))
            states = {m["id"]:m["severity"] for m in blocked["metrics"]}
            self.assertEqual(states.pop("state"), "warning")
            self.assertEqual(list(states.values()), ["unknown"])
            hello2 = runner.handle(dict(type="describe", protocol_version=1,
                                        supported_versions=[2, 1], request_id="d"),
                                   spec, module.analyze)
            self.assertEqual(hello2["protocol_version"], 2)
            reply2 = runner.handle(dict(req, protocol_version=2), spec, module.analyze)
            values = {m["id"]: m["value"] for m in reply2["metrics"]}
            if module is cargo:
                self.assertEqual(values["state"], "normal")
            else:
                self.assertEqual(list(values), ["modules"])
                self.assertEqual([f["type"] for f in hello2["metrics"]], ["segments"])
                hidden = runner.handle(dict(req, protocol_version=2), spec,
                                       lambda *_a, **_kw: ({"state": "疑似遮挡"}, "warning"))
                self.assertIsNone(hidden["metrics"][0]["value"])
                self.assertEqual(hidden["metrics"][0]["detail"], "疑似遮挡")
                self.assertEqual([x["state"] for x in values["modules"]], ["active", "inactive"])
            image["width"] += 1
            with self.assertRaises(ValueError):
                runner.handle(req, spec, module.analyze)
