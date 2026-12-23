import { it, expect } from "vitest";
import { renderToStaticMarkup as render } from "react-dom/server";
import { eta, Value } from "./HudValue";
import {
	columnWidth,
	recommended,
	dashboardSize,
	type MonitorConfig,
	type Metric,
} from "./monitor";
it("distinguishes a locally elapsed ETA from detector confirmation", () => {
	expect(eta(135000, true)).toBe("2:15");
	expect(eta(135000, false, 127000)).toBe("00:08");
	expect(eta(4365000, true)).toBe("1h12");
	expect(eta(4365000, false)).toBe("1:12:45");
	expect(eta(8000, true, 8200)).toBe("00:00");
	expect(eta(0, false)).toBe("完成");
	expect(eta(0, true)).toBe("✓");
});
it("keeps separate column widths and expands long segment bars", () => {
	const fields = ["counter", "progress", "segments", "status", "eta"].map(
		(type) => ({
			type,
			id: type,
			label: type,
			states: [{ id: "on", label: "运行" }],
		}),
	);
	for (const compact of [true, false]) {
		expect(
			fields.reduce((n, f) => n + recommended(f, compact), compact ? 88 : 108),
		).toBe(compact ? 274 : 416);
	}
	const col = {
		id: "a",
		width: 140,
		compact_width: 31,
		name: "a",
		hidden: false,
	};
	expect(columnWidth(col, fields[0], false)).toBe(140);
	expect(columnWidth(col, fields[0], true)).toBe(31);
	expect(columnWidth(col, { ...fields[2], max_segments: 32 }, true)).toBe(164);
});
it("renders individual states in order, count mode, exact hover text and unknown values", () => {
	const display = (type: string, value: Metric["value"], compact = true) =>
		render(
			<Value
				compact={compact}
				field={{
					type,
					id: type,
					label: type,
					states: [{ id: "on", label: "运行" }],
				}}
				metric={{ id: type, value, severity: "normal", confidence: 1 }}
			/>,
		);
	const html = display(
		"segments",
		(["inactive", "unknown", "active"] as const).map((state, i) => ({
			state,
			id: String(i),
			label: String(i),
			severity: "normal",
			confidence: 1,
		})),
	);
	expect(html).toMatch(/停转.*未知.*运行/);
	expect(display("segments", { current: 2, total: 3 }, false)).toContain("2/3");
	expect(display("counter", 1280)).toMatch(/1,280.*1.3k/);
	expect(display("eta", null)).toContain("未知");
});
it("fits changing content even when locked and preserves only explicit manual sizes", () => {
	const d: MonitorConfig["dashboard"] = {
		mode: "standard",
		auto_fit: true,
		compact_auto_fit: true,
		locked: true,
		geometry: [10, 20, 736, 98],
		compact_size: [230, 80],
		visible: true,
		header: false,
		opacity: 92,
		columns: [],
		order: [],
	};
	expect(dashboardSize(d, 316, 88, true)).toEqual({
		manual: false,
		width: 316,
		height: 88,
	});
	expect(dashboardSize(d, 252, 110, true).width).toBe(252);
	d.auto_fit = false;
	expect(dashboardSize(d, 252, 110, true)).toEqual({
		manual: true,
		width: 736,
		height: 98,
	});
	d.mode = "compact";
	expect(dashboardSize(d, 100, 18, true)).toEqual({
		manual: false,
		width: 120,
		height: 36,
	});
	d.compact_auto_fit = false;
	expect(dashboardSize(d, 100, 18, true).width).toBe(230);
	d.compact_auto_fit = true;
	expect(dashboardSize(d, 200, 72, true).width).toBe(200);
});
