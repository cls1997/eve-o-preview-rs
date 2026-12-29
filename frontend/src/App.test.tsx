import { renderToStaticMarkup as render } from "react-dom/server";
import { expect, it } from "vitest";
import { Clients, Permissions } from "./App";
import { DashboardSettings } from "./Dashboard";
import type { Client, Model } from "./model";

it("shows only missing Mac permissions", () => {
	expect(render(<Permissions />)).toBe("");
	expect(render(<Permissions mask={3} />)).toBe("");
	expect(render(<Permissions mask={1} />)).toContain("允许辅助功能");
	expect(render(<Permissions mask={1} />)).not.toContain("允许屏幕录制");
	expect(render(<Permissions mask={2} />)).toContain("允许屏幕录制");
	const m = model();
	m.mac = 3;
	m.captures.window = "ScreenCaptureKit";
	expect(render(<Clients m={m} />)).not.toMatch(/WGC|DWM/);
});
function model(client: Partial<Client> = {}) {
	const pilot = { id: "p", name: "Test Pilot" };
	return {
		active: pilot.id,
		paused: false,
		captures: { window: "WGC" },
		clients: [
			{
				...pilot,
				temporary: false,
				conflict: false,
				source: {
					id: "window",
					title: "EVE",
					width: 1920,
					height: 1080,
					minimized: false,
				},
				...client,
			},
		],
		config: {
			roster: { characters: [{ ...pilot, preview_enabled: true, rois: [] }] },
			links: { bindings: [] },
			dashboard: { mode: "standard", columns: [], order: [], opacity: 90 },
		},
	} as unknown as Model;
}

it("distinguishes the foreground client from its sampling session", () => {
	const m = model();
	const card = () => render(<Clients m={m} />);
	expect(card()).toContain("当前窗口");
	expect(card()).toContain("1920 × 1080");
	expect(card()).toContain("WGC");
	m.paused = true;
	expect(card()).not.toContain("WGC");
	expect(card()).toContain("全局预览");
	m.clients[0].source.minimized = true;
	expect(card()).toContain("已最小化");
	expect(card()).not.toContain("当前窗口");
});

it("does not present conflicting windows as active or allow switching", () => {
	const html = render(<Clients m={model({ conflict: true })} />);
	expect(html).toContain("绑定冲突");
	expect(html).not.toContain("当前窗口");
	expect(html).toMatch(
		/<button [^>]*aria-label="切换到 Test Pilot"[^>]*disabled/,
	);
	expect(html).not.toContain("全局预览");
	expect(html).toContain("绑定");
});

it("keeps temporary windows switchable without showing saved character controls", () => {
	const m = model({ id: "guest-slot-1", temporary: true });
	const html = render(<Clients m={m} />);
	expect(html).toContain("临时窗口");
	expect(html).not.toContain("全局预览");
	expect(html).not.toContain("disabled");
});

it("distinguishes empty dashboards and a global capture pause", () => {
	const m = model();
	m.clients = [];
	expect(render(<Clients m={m} />)).toContain("等待 EVE 客户端");
	const html = render(<DashboardSettings m={m} />);
	expect(html).toContain("未关联检测器");
	expect(html).toContain("前往 ROI 设置");
	m.paused = true;
	expect(render(<DashboardSettings m={m} />)).toContain("全局捕获已暂停");
});
