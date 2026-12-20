import type { Config } from "./model";

export type Addition = { character: string } | { group: string };
export function planAccountMerge(
	keys: Config["hotkeys"],
	targetId: string,
	addition: Addition,
) {
	const target = keys.accounts.find((a) => a.id === targetId);
	const source =
		"group" in addition
			? keys.accounts.find((a) => a.id === addition.group)
			: undefined;
	if (
		!target ||
		("group" in addition
			? !source || source === target
			: keys.accounts.some((a) => a.members.includes(addition.character)))
	)
		throw new Error("账号组已变化，请重新选择");
	const members = [
		...new Set([
			...target.members,
			...("character" in addition
				? [addition.character]
				: (source?.members ?? [])),
		]),
	];
	const choices = new Map<string, string>();
	for (const group of [target, source])
		if (group?.shortcut) choices.set(group.shortcut, group.name);
	for (const id of members)
		if (keys.characters[id]) choices.set(keys.characters[id], id);
	return {
		choices,
		apply(key = choices.keys().next().value ?? "") {
			if (choices.size && !choices.has(key))
				throw new Error("快捷键已变化，请重新选择");
			target.members = members;
			target.shortcut = key;
			for (const id of members) delete keys.characters[id];
			if (source) keys.accounts.splice(keys.accounts.indexOf(source), 1);
		},
	};
}
