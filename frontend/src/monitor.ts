import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { report, type Config } from "./model";
export type Scalar = number | string | boolean;
export type Scope = "local" | "shared" | "overridable";
export function scopeOf(f: Field, calibration?: string): Scope {
	return f.editor === "circles" || f.id === calibration
		? "local"
		: (f.scope ?? "overridable");
}
export type Segment = {
	id: string;
	label: string;
	state: "active" | "inactive" | "unknown";
	severity: string;
	confidence: number;
};
export type Field = {
	states?: { id: string; label: string; icon?: string }[];
	max_segments?: number;
	scope?: Scope;
	editor?: string;
	count_from?: string;
	min_radius?: number;
	max_radius?: number;
	margin?: number;
	id: string;
	label: string;
	type: string;
	min?: number;
	max?: number;
	default?: Scalar;
	options?: string[];
	unit?: string;
};
export type Metric = {
	id: string;
	value: Scalar | Segment[] | { current: number; total: number } | null;
	sample_ms?: number;
	detail?: string;
	severity: string;
	confidence: number;
};
export type Detector = {
	id: string;
	name: string;
	enabled: boolean;
	command: string;
	args: string[];
	working_directory: string;
	timeout_ms: number;
};
export type Plan = Omit<
	Binding,
	"character_id" | "roi_id" | "alias" | "enabled" | "plan_id" | "overrides"
> & { name: string };
export type Binding = {
	plan_id?: string;
	overrides?: string[];
	id: string;
	alias: string;
	enabled: boolean;
	detector_id: string;
	character_id: string;
	roi_id: string;
	interval_ms: number;
	heartbeat_ms: number;
	debounce_count: number;
	gate: number;
	params: Record<string, Scalar>;
};
export type Column = {
	id: string;
	name: string;
	width: number;
	compact_width?: number;
	show_value?: boolean;
	hidden: boolean;
};
export type MonitorConfig = {
	registry: { detectors: Detector[] };
	links: { plans: Plan[]; bindings: Binding[] };
	dashboard: {
		mode: "standard" | "compact";
		auto_fit: boolean;
		compact_auto_fit: boolean;
		header: boolean;
		opacity: number;
		compact_size: number[];
		order: string[];
		columns: Column[];
		visible: boolean;
		locked: boolean;
		geometry: number[];
	};
};
type Health = {
	pid?: number;
	error: string;
	requests: number;
	failures: number;
	timeouts: number;
	restarts: number;
	total_ms: number;
	samples: number;
	skipped: number;
	log: string[];
	description?: {
		calibration?: string;
		name: string;
		version: string;
		description: string;
		metrics: Field[];
		parameters: Field[];
	};
};
export type Status = {
	paused: boolean;
	health: Record<string, Health>;
	errors: Record<string, string>;
	values: Record<
		string,
		{ metrics: Record<string, Metric>; age: number; error: string }
	>;
};
export const command = <T = void>(op: string, id = "") =>
	invoke<T>("monitor", { op, id });
export function useMonitor(enabled = true) {
	const [s, set] = useState<Status>({
		paused: false,
		health: {},
		values: {},
		errors: {},
	});
	useEffect(() => {
		if (!enabled) return;
		let stop = false;
		let timer: number;
		async function poll() {
			try {
				const next = await command<Status>("status");
				if (!stop) set(next);
			} catch (e) {
				if (!stop) set({ paused: false, health: {}, values: {}, errors: {} });
				report(e);
			} finally {
				if (!stop) timer = window.setTimeout(poll, 400);
			}
		}
		void poll();
		return () => {
			stop = true;
			clearTimeout(timer);
		};
	}, [enabled]);
	return s;
}
export function dashboardSize(
	d: MonitorConfig["dashboard"],
	width: number,
	height: number,
	hasRows: boolean,
) {
	const compact = d.mode === "compact";
	const auto = compact ? d.compact_auto_fit : d.auto_fit;
	const [w, h] = compact ? d.compact_size : d.geometry.slice(2);
	if (auto === false && w > 0 && h > 0)
		return { manual: true, width: w, height: h };
	return {
		manual: false,
		width: Math.max(120, hasRows ? width : 280),
		height: Math.max(36, hasRows ? height : 70),
	};
}
export function recommended(f: Field, compact: boolean) {
	const widths: Record<string, number[]> = {
		counter: [40, 30],
		progress: [80, 44],
		status: [64, 20],
		segments: [64, 48],
		eta: [60, 44],
	};
	if (f.type === "status" && !f.states) return compact ? 56 : 88;
	return widths[f.type]?.[compact ? 1 : 0] ?? (compact ? 56 : 88);
}
export function columnWidth(x: Column, f: Field, compact: boolean) {
	const stored = compact ? x.compact_width : x.width;
	const minimum = f.type === "segments" ? (f.max_segments ?? 1) * 5 + 4 : 20;
	return Math.max(minimum, Math.min(900, stored || recommended(f, compact)));
}
export function matrix(c: Config, s: Status) {
	const fields = new Map<string, Field>(),
		cols = new Map<string, Column>(),
		cells = new Map<string, Map<string, { b: Binding; field: Field }>>();
	const index = (id: string, order: string[]) =>
		order.includes(id) ? order.indexOf(id) : Infinity;
	const rows = c.roster.characters
		.filter((p) => c.links.bindings.some((b) => b.character_id === p.id))
		.sort(
			(a, b) => index(a.id, c.dashboard.order) - index(b.id, c.dashboard.order),
		);
	for (const b of c.links.bindings) {
		const row = cells.get(b.character_id) ?? new Map();
		cells.set(b.character_id, row);
		for (const f of s.health[b.detector_id]?.description?.metrics ?? []) {
			const key = JSON.stringify([b.detector_id, f.id, b.alias]);
			const id = row.has(key) ? `${key}#${b.id}` : key;
			const suffix =
				b.alias ||
				(id !== key
					? c.roster.characters
							.find((p) => p.id === b.character_id)
							?.rois.find((r) => r.id === b.roi_id)?.name || b.id.slice(0, 6)
					: "");
			fields.set(id, f);
			cols.set(
				id,
				c.dashboard.columns.find((x) => x.id === id) ?? {
					id,
					name: f.label + (suffix ? ` · ${suffix}` : ""),
					width: 0,
					hidden: false,
				},
			);
			row.set(id, { b, field: f });
		}
	}
	const order = c.dashboard.columns.map((x) => x.id);
	return {
		rows,
		fields,
		cells,
		columns: Array.from(cols.values()).sort(
			(a, b) => index(a.id, order) - index(b.id, order),
		),
	};
}
