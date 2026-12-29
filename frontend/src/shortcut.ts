export function shortcut(
	code: string,
	mods: Pick<KeyboardEvent, "ctrlKey" | "altKey" | "shiftKey" | "metaKey">,
) {
	const keys = [
		mods.ctrlKey && "Ctrl",
		mods.altKey && "Alt",
		mods.shiftKey && "Shift",
		mods.metaKey && "Super",
	].filter(Boolean);
	if (/^(Control|Shift|Alt|Meta)(Left|Right)$/.test(code))
		return { hint: `${keys.join("+")}+…` };
	const main = code.replace(/^Key(?=[A-Z]$)|^Digit(?=\d$)|^Arrow/, "");
	if (
		!/^(?:[A-Z0-9]|F(?:[1-9]|1\d|2[0-4])|Left|Right|Up|Down|Numpad(?:\d|Add|Subtract|Multiply|Divide|Decimal)|Space|Tab|Enter|Insert|Delete|Home|End|PageUp|PageDown|Backspace|Minus|Equal|Comma|Period|Slash|Backslash|BracketLeft|BracketRight|Quote|Semicolon|Backquote|Escape)$/.test(
			main,
		)
	)
		return { hint: "换一个按键" };
	return { value: [...keys, main].join("+") };
}
export function readable(raw: string) {
	const parts = raw.split("+");
	const code = parts.pop() ?? "";
	const parsed = shortcut(code, {
		ctrlKey: parts.includes("control"),
		altKey: parts.includes("alt"),
		shiftKey: parts.includes("shift"),
		metaKey: parts.includes("super"),
	});
	return parsed.value ?? raw;
}

// Saved shortcuts already contain the user-facing modifiers, unlike native events.
export function shortcutLabel(
	value: string,
	mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform),
) {
	if (mac)
		return value
			.replace("Ctrl+", "⌃")
			.replace("Alt+", "⌥")
			.replace("Shift+", "⇧")
			.replace("Super+", "⌘");
	return value.replace("Super+", "Win+");
}
