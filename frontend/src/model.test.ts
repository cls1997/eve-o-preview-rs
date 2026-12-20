import { it, expect } from "vitest";
import { pixels, normalized } from "./model";
it("round trips individual pixels", () => {
	for (const width of [1920, 2560, 3840])
		for (const x of [0, 1, 13, width - 1])
			expect(pixels(normalized(x, 4, 1, 1, width, 100), width, 100)).toEqual({
				x,
				y: 4,
				w: 1,
				h: 1,
			});
});
it("clamps past the bottom right", () =>
	expect(pixels(normalized(88, 99, 100, 8, 100, 100), 100, 100)).toEqual({
		x: 88,
		y: 99,
		w: 12,
		h: 1,
	}));

import { snapshot, restore, type Config } from "./model";
it("restores two layouts independently of character order and ROI content", () => {
	const roi = {
		id: "r",
		name: "old",
		scale: 1,
		enabled: true,
		rect: { x: 0, y: 0, w: 1, h: 1 },
	};
	const pilot = { id: "a", preview_enabled: true, name: "A", rois: [roi] };
	const c = {
		settings: { layout: { locked: false }, preview: { width: 320 } },
		layouts: { overlays: [] },
		roster: { characters: [pilot] },
		profiles: { current: "", profiles: [] },
	} as unknown as Config;
	const a = snapshot(c, "A", []);
	restore(c, a);
	c.layouts.overlays[0].x = 120;
	c.layouts.overlays[1].locked = true;
	roi.scale = 2;
	roi.name = "new";
	pilot.preview_enabled = false;
	const b = snapshot(c, "B", []);
	c.roster.characters.unshift({
		id: "b",
		name: "B",
		preview_enabled: true,
		rois: [],
	});
	restore(c, a);
	expect(roi.scale).toBe(1);
	expect(roi.name).toBe("new");
	expect(c.layouts.overlays[0].x).toBe(16);
	expect(pilot.preview_enabled).toBe(true);
	restore(c, b);
	expect(roi.scale).toBe(2);
	expect(c.layouts.overlays[0].x).toBe(120);
	expect(c.layouts.overlays[1].locked).toBe(true);
	expect(pilot.preview_enabled).toBe(false);
});
