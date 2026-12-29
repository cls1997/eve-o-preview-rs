import { invoke } from "@tauri-apps/api/core";
import { create } from "zustand";
export type Rect = { x: number; y: number; w: number; h: number };
export type Roi = {
	id: string;
	name: string;
	rect: Rect;
	enabled: boolean;
	scale: number;
};
export type Character = {
	id: string;
	name: string;
	preview_enabled: boolean;
	rois: Roi[];
};
export type Client = {
	id: string;
	name: string;
	temporary: boolean;
	conflict: boolean;
	source: {
		id: string;
		title: string;
		width: number;
		height: number;
		minimized: boolean;
	};
};
export type Settings = {
	preview: {
		width: number;
		fps: number;
		display_fps?: number;

		show_character_name: boolean;
		always_on_top: boolean;
		hide_when_inactive: boolean;
		hide_delay_ms: number;
	};
	highlight: { enabled: boolean; color: string; width: number };
	layout: {
		locked: boolean;
		grid_enabled: boolean;
		grid_size: number;
		edge_enabled: boolean;
		edge_distance: number;
	};
	application: { close_to_tray: boolean };
	roi: { default_scale: number };
};
export type Layout = {
	character_id: string;
	roi_id: string;
	kind: string;
	x: number;
	y: number;
	width: number;
	monitor: string;
	locked: boolean;
	unlocked?: boolean;
};
export type Group = {
	id: string;
	name: string;
	members: string[];
	next: string;
	previous: string;
};
export type Profile = {
	name: string;
	locked: boolean;
	entries: { layout: Layout; enabled: boolean; scale: number }[];
};
export type Config = import("./monitor").MonitorConfig & {
	rotation: { groups: Group[] };
	profiles: { current: string; profiles: Profile[] };
	settings: Settings;
	roster: { characters: Character[] };
	templates: { templates: Roi[] };
	layouts: { overlays: Layout[] };
	hotkeys: {
		accounts: {
			id: string;
			name: string;
			shortcut: string;
			members: string[];
		}[];
		global: Record<string, string>;
		characters: Record<string, string>;
	};
};
export type Model = {
	mac?: number;
	acceptance?: boolean;
	directory: string;
	positions: Layout[];
	config: Config;
	revision: number;
	clients: Client[];
	active: string;
	hidden: boolean;
	paused: boolean;
	error: string;
	readonly: boolean;
	captures: Record<string, string>;
};
export type View = {
	layout: Layout;
	client: string;
	source: string;
	name: string;
	roi: string;
	locked: boolean;

	active: boolean;
	visible: boolean;
	settings: Settings;
};
export const scales = [0.5, 1, 1.5, 2, 3, 4];
export const useApp = create<{
	model?: Model;
	message: string;
	page: number;
	pilot: string;
	createRoi?: string;
}>(() => ({ message: "", page: 0, pilot: "" }));
export const report = (e: unknown) => useApp.setState({ message: String(e) });
export async function refresh() {
	const model = await invoke<Model>("status");
	const old = useApp.getState().model;
	if (
		!old ||
		(old.revision <= model.revision &&
			JSON.stringify(old) !== JSON.stringify(model))
	)
		useApp.setState({ model });
}
export async function edit(fn: (c: Config) => unknown) {
	const model = useApp.getState().model;
	if (!model) return false;
	const config = structuredClone(model.config);
	if (fn(config) === false) return false;
	try {
		await invoke("save", { config, revision: model.revision });
		report("");
		await refresh();
		return true;
	} catch (e) {
		report(e);
		await refresh();
		return false;
	}
}
export const action = (target: string) =>
	invoke("action", { target }).then(refresh).catch(report);
export function normalized(
	x: number,
	y: number,
	w: number,
	h: number,
	width: number,
	height: number,
): Rect {
	const a = Math.max(0, Math.min(width - 1, Math.round(x))),
		b = Math.max(0, Math.min(height - 1, Math.round(y)));
	return {
		x: a / width,
		y: b / height,
		w: Math.max(1, Math.min(width - a, Math.round(w))) / width,
		h: Math.max(1, Math.min(height - b, Math.round(h))) / height,
	};
}
export function pixels(r: Rect, w: number, h: number) {
	const x = Math.floor(r.x * w + 1e-8),
		y = Math.floor(r.y * h + 1e-8);
	return {
		x,
		y,
		w: Math.ceil((r.x + r.w) * w - 1e-8) - x,
		h: Math.ceil((r.y + r.h) * h - 1e-8) - y,
	};
}
export function packet(data: ArrayBuffer) {
	if (!data.byteLength) return;
	const [seq, w, h, age] = new Uint32Array(data, 0, 4);
	return {
		seq,
		age,
		image: new ImageData(new Uint8ClampedArray(data, 16), w, h),
	};
}

export function snapshot(
	c: Config,
	name: string,
	positions: Layout[],
): Profile {
	const entries: Profile["entries"] = [];
	const all = [...c.layouts.overlays, ...positions];
	for (const p of c.roster.characters) {
		for (const r of [
			{ id: "", enabled: p.preview_enabled, scale: 1 },
			...p.rois,
		]) {
			const n = entries.length;
			const layout = all.find(
				(l) => l.character_id === p.id && l.roi_id === r.id,
			) ?? {
				character_id: p.id,
				roi_id: r.id,
				kind: r.id ? "roi" : "preview",
				monitor: "",
				x: 16 + (c.settings.preview.width + 24) * Math.floor(n / 4),
				y:
					16 +
					Math.max(208, Math.round(c.settings.preview.width * 0.75) + 8) *
						(n % 4),
				width: c.settings.preview.width,
				locked: false,
				unlocked: false,
			};
			entries.push({
				layout: { ...layout },
				enabled: r.enabled,
				scale: r.scale,
			});
		}
	}
	return { name, locked: c.settings.layout.locked, entries };
}
export function restore(c: Config, profile: Profile) {
	c.settings.layout.locked = profile.locked;
	c.profiles.current = profile.name;
	for (const { layout: l, enabled, scale } of profile.entries) {
		const p = c.roster.characters.find((x) => x.id === l.character_id);
		if (!p) continue;
		if (l.roi_id) {
			const roi = p.rois.find((x) => x.id === l.roi_id);
			if (!roi) continue;
			roi.enabled = enabled;
			roi.scale = scale;
		} else p.preview_enabled = enabled;
		c.layouts.overlays = c.layouts.overlays.filter(
			(x) => x.character_id !== p.id || x.roi_id !== l.roi_id,
		);
		c.layouts.overlays.push({ ...l });
	}
}

// Read the latest revision only after the previous registration and refresh finish.
let pendingShortcut = Promise.resolve();
export function editShortcut(fn: (c: Config) => unknown) {
	const result = pendingShortcut.then(() => edit(fn));
	pendingShortcut = result.then(() => {}, report);
	return result;
}
