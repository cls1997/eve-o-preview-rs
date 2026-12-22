import { it, expect } from "vitest";
import { sharedFields, fromBinding, patch } from "./Plans";
import type { Binding } from "./monitor";
it("shares defaults and excludes both calibration declarations", () => {
	const fields = sharedFields(
		[
			{ id: "rings", label: "local", type: "string", editor: "circles" },
			{ id: "pos", label: "pos", type: "string" },
			{ id: "white", label: "white", type: "integer", default: 145 },
		],
		"pos",
	);
	const b: Binding = {
		id: "b",
		alias: "",
		enabled: true,
		character_id: "pilot",
		roi_id: "r",
		interval_ms: 500,
		heartbeat_ms: 10000,
		debounce_count: 3,
		params: { rings: "a", pos: "b" },
		detector_id: "a",
		plan_id: "p",
		gate: 4,
	};
	const p = fromBinding(b, fields, "test");
	expect(p.params).toEqual({ white: 145 });
	const data = new FormData();
	data.set("apply:debounce_count", "on");
	data.set("debounce_count", "9");
	data.set("gate", "0");
	data.set("apply:p:rings", "on");
	data.set("p:rings", "other");
	data.set("apply:p:white", "on");
	data.set("p:white", "160");
	expect(patch(b, data, fields)).toBe(2);
	expect(b.params).toEqual({ rings: "a", pos: "b", white: 160 });
	expect(b.gate).toBe(4);
	expect(b.debounce_count).toBe(9);
	expect(b.overrides).toEqual(["debounce_count", "p:white"]);
});

it("blocks local and plan-only fields in member patches", () => {
	const b: Binding = {
		id: "b",
		alias: "",
		enabled: true,
		character_id: "c",
		roi_id: "r",
		detector_id: "d",
		plan_id: "p",
		interval_ms: 500,
		heartbeat_ms: 10000,
		debounce_count: 3,
		gate: 4,
		params: {},
	};
	const data = new FormData();
	for (const id of ["a", "b", "c"]) {
		data.set(`apply:p:${id}`, "on");
		data.set(`p:${id}`, "5");
	}
	expect(
		patch(b, data, [
			{ id: "a", type: "integer", label: "A", scope: "shared" },
			{ id: "b", type: "integer", label: "B", scope: "local" },
			{ id: "c", type: "integer", label: "C" },
		]),
	).toBe(1);
	expect(b.params).toEqual({ c: 5 });
	expect(b.overrides).toEqual(["p:c"]);
});
