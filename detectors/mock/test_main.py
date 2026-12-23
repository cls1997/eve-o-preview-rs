import unittest
from unittest.mock import patch
from main import handle, MODES


class Protocol(unittest.TestCase):
    def setUp(self):
        self.req = dict(request_id="1", type="detect", params={}, image=dict(
            width=1, height=1, format="png_base64",
            data="iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="))

    def test_v2(self):
        hello = handle(dict(type="describe", request_id="hello", protocol_version=1,
                            supported_versions=[2, 1]), 0)
        self.assertEqual(hello["protocol_version"], 2)
        self.req.update(protocol_version=2, params=dict(mode="multiple"))
        result = handle(self.req, 0)
        self.assertEqual([m["id"] for m in result["metrics"]],
                         [f["id"] for f in hello["metrics"]])
        data = {m["id"]: m["value"] for m in result["metrics"]}
        self.assertEqual(data["remaining"], 135000)
        self.assertEqual(data["modules"][3]["state"], "unknown")
        self.assertEqual(data["slots"], dict(current=4, total=5))

    def test_input(self):
        self.req["image"]["width"] = 2
        with self.assertRaises(ValueError):
            handle(self.req, 0)

    @patch("main.time.sleep")
    def test_modes(self, sleep):
        for mode in MODES:
            self.req["params"]["mode"] = mode
            if mode == "crash":
                with self.assertRaises(SystemExit):
                    handle(self.req, 7)
                continue
            r = handle(self.req, 7)
            if mode == "invalid_json":
                self.assertIsNone(r)
                continue
            self.assertEqual(r["request_id"] == "1", mode != "wrong_id")
            self.assertEqual(len(r["metrics"]), 5)
            if mode == "pulse":
                self.assertEqual(r["metrics"][0]["severity"], "critical")
            if mode == "uncertain":
                self.assertLess(r["metrics"][0]["confidence"], 0.5)
        sleep.assert_called_once()
