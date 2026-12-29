import { expect, it } from "vitest";
import { shortcut, readable, shortcutLabel } from "./shortcut";
const mods = { ctrlKey: true, altKey: true, shiftKey: false, metaKey: false };
it("keeps modifier codes in storage and shows Mac symbols", () => {
	expect(shortcutLabel("Ctrl+Alt+Shift+Super+1", true)).toBe("⌃⌥⇧⌘1");
});
it("records physical combinations", () => {
	expect(shortcut("Digit1", mods).value).toBe("Ctrl+Alt+1");
	expect(shortcut("Numpad1", mods).value).toBe("Ctrl+Alt+Numpad1");
	expect(shortcut("ArrowLeft", mods).value).toBe("Ctrl+Alt+Left");
	expect(shortcut("KeyQ", { ...mods, shiftKey: true }).value).toBe(
		"Ctrl+Alt+Shift+Q",
	);
	expect(shortcut("ControlLeft", mods).value).toBeUndefined();
	expect(shortcut("Unidentified", mods).value).toBeUndefined();
});
it("normalizes registered shortcuts", () => {
	expect(readable("shift+control+alt+KeyA")).toBe("Ctrl+Alt+Shift+A");
	expect(readable("F8")).toBe("F8");
	expect(readable("Escape")).toBe("Escape");
});
it("keeps saved modifiers visible when choosing between account shortcuts", () => {
	expect(shortcutLabel("Ctrl+1", false)).toBe("Ctrl+1");
	expect(shortcutLabel("Ctrl+Alt+Shift+Left", false)).toBe(
		"Ctrl+Alt+Shift+Left",
	);
	expect(shortcutLabel("Ctrl+Super+1", false)).toBe("Ctrl+Win+1");
});
