import { expect, it, vi } from "vitest";
import { editShortcut, useApp, type Model, type Config } from "./model";
const { ipc } = vi.hoisted(() => ({ ipc: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: ipc }));
it("serializes edits and keeps the registered value on conflict", async () => {
	let model = {
		revision: 1,
		config: {
			hotkeys: { characters: { pilot: "F1" } },
			rotation: { groups: [{ next: "F2" }] },
		},
	} as unknown as Model;
	useApp.setState({ model });
	ipc.mockImplementation(
		async (cmd: string, args: { revision: number; config: Config }) => {
			if (cmd === "status") return model;
			expect(cmd).toBe("save");
			expect(args.revision).toBe(model.revision);
			if (
				args.config.rotation.groups[0].next ===
				args.config.hotkeys.characters.pilot
			)
				throw "快捷键重复";
			model = { ...model, config: args.config, revision: model.revision + 1 };
		},
	);
	const first = editShortcut((c) => {
		c.hotkeys.characters.pilot = "F3";
	});
	const conflict = editShortcut((c) => {
		c.rotation.groups[0].next = "F3";
	});
	expect(await Promise.all([first, conflict])).toEqual([true, false]);
	expect(useApp.getState().message).toBe("快捷键重复");
	expect(model.config.hotkeys.characters.pilot).toBe("F3");
	expect(model.config.rotation.groups[0].next).toBe("F2");
	expect(
		await editShortcut((c) => {
			c.rotation.groups[0].next = "";
		}),
	).toBe(true);
	expect(model.config.rotation.groups[0].next).toBe("");
	expect(useApp.getState().message).toBe("");
});
