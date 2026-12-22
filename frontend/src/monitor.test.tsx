import { expect, it } from "vitest";
import { renderToStaticMarkup as render } from "react-dom/server";
import { matrix, type Status, type Binding } from "./monitor";
import type { Config } from "./model";
import { Parameter, ScopedInput } from "./Registry";
import { Value, moveSlots } from "./Dashboard";
import { Circles, layout } from "./Circles";

it("draws saved rings in ROI pixels, rejecting malformed or stale layouts", () => {
	const frame = { width: 144, height: 55, data: "AA==" };
	const value = {
		width: 144,
		height: 55,
		circles: [
			[42.5, 27.5, 21],
			[96.5, 27.5, 21],
		],
	};
	expect(layout(JSON.stringify(value), frame)).toEqual(value);
	expect(layout({ ...value, width: 145 }, frame)).toBeUndefined();
	expect(layout({ ...value, circles: [[1, 2, -1]] })).toBeUndefined();
	const html = render(
		<Circles
			value={value}
			frame={frame}
			count={2}
			onChange={() => undefined}
		/>,
	);
	expect(html).toContain('viewBox="0 0 144 55"');
	expect(html).toContain("translate(43 28)");
	expect(html.match(/<circle /g)).toHaveLength(2);
	expect(html).toContain('r="21"');
});

const field = {
	id: "ratio",
	label: "比例",
	type: "progress",
	min: 10,
	max: 100,
	unit: "%",
};
it("renders a declared metric, escapes labels and supports missing data", () => {
	expect(
		render(
			<Value
				field={field}
				metric={{ id: "ratio", value: 32, severity: "warning", confidence: 1 }}
			/>,
		),
	).toContain('value="22"');
	expect(render(<Value field={field} />)).toContain("未知");
	for (const type of ["integer", "number", "boolean", "enum", "string"]) {
		const html = render(
			<Parameter
				f={{
					...field,
					type,
					label: "<script>",
					options: ["first"],
					default: "first",
				}}
			/>,
		);
		expect(html).toContain("&lt;script&gt;");
		expect(html).toContain(type === "enum" ? "<select" : "<input");
	}
});
it("merges columns across pilots without replacing duplicate bindings", () => {
	const link = (id: string, character_id: string, alias = "") =>
		({ id, character_id, detector_id: "d", alias }) as Binding;
	const c = {
		dashboard: { order: ["b", "a"], columns: [] },
		links: {
			bindings: [
				link("1", "a"),
				link("2", "b"),
				link("3", "a", "second"),
				link("4", "a"),
			],
		},
		roster: {
			characters: [
				{ id: "a", rois: [] },
				{ id: "b", rois: [] },
			],
		},
	} as unknown as Config;
	const s = {
		health: { d: { description: { metrics: [field] } } },
	} as unknown as Status;
	const { columns, rows, cells } = matrix(c, s);
	expect(columns).toHaveLength(3);
	expect(rows[0].id).toBe("b");
	expect(cells.get("b")?.get(columns[0].id)?.b.id).toBe("2");
	expect(cells.get("a")?.get(columns[0].id)?.b.id).toBe("1");
	expect(columns[1].name).toContain("second");
});

it("renders inheritance separately from the parameter value", () => {
	const props = {
		linked: true,
		value: 5,
		shared: 5,
		override: false,
		toggle: () => {},
	};
	const field = { id: "x", label: "X", type: "integer" };
	expect(render(<ScopedInput {...props} field={field} />)).toContain(
		'checked=""',
	);
	expect(render(<ScopedInput {...props} field={field} override />)).toContain(
		'name="p:x"',
	);
	expect(
		render(
			<ScopedInput {...props} field={{ ...field, scope: "shared" }} override />,
		),
	).toContain('disabled=""');
	expect(
		render(<ScopedInput {...props} field={{ ...field, scope: "local" }} />),
	).not.toContain("checkbox");
	expect(
		render(
			<ScopedInput
				{...props}
				field={{ ...field, scope: "shared" }}
				linked={false}
			/>,
		),
	).toContain('name="p:x"');
});

it("moves rows and visible columns without moving hidden slots", () => {
	const items = ["a", "hidden", "b", "c"];
	expect(moveSlots(items, [0, 2, 3], 0, 2)).toEqual(["b", "hidden", "c", "a"]);
	expect(moveSlots(items, [0, 1, 2, 3], 3, 0)).toEqual([
		"c",
		"a",
		"hidden",
		"b",
	]);
	expect(moveSlots(items, [0, 2, 3], 1, -1)).toBe(items);
	expect(items).toEqual(["a", "hidden", "b", "c"]);
});
