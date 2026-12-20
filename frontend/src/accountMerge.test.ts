import { expect, it } from "vitest";
import { planAccountMerge } from "./accountMerge";
function setup() {
	return {
		global: {},
		characters: { p: "F1", other: "F3" },
		accounts: [
			{ id: "a", name: "A", members: [] as string[], shortcut: "" },
			{ id: "b", name: "B", members: ["q"], shortcut: "F2" },
		],
	};
}
it("加入后转移直达键", () => {
	const keys = setup();
	planAccountMerge(keys, "a", { character: "p" }).apply();
	expect(keys.accounts[0]).toMatchObject({ members: ["p"], shortcut: "F1" });
	expect(keys.characters).toEqual({ other: "F3" });
});
it.each(["F1", "F2"])("合并前不写入，保留 %s", (key) => {
	const keys = setup();
	planAccountMerge(keys, "a", { character: "p" }).apply();
	const before = structuredClone(keys);
	const plan = planAccountMerge(keys, "a", { group: "b" });
	expect([...plan.choices.keys()]).toEqual(["F1", "F2"]);
	expect(keys).toEqual(before);
	plan.apply(key);
	expect(keys.accounts).toEqual([
		{ id: "a", name: "A", shortcut: key, members: ["p", "q"] },
	]);
});
it("角色与组冲突可保留组键", () => {
	const keys = setup();
	const plan = planAccountMerge(keys, "b", { character: "p" });
	expect(plan.choices.size).toBe(2);
	plan.apply("F2");
	expect(keys.characters).toEqual({ other: "F3" });
	expect(keys.accounts[1].shortcut).toBe("F2");
});
