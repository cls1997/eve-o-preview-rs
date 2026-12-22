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
export type Field = {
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
	value: Scalar;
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
	hidden: boolean;
};
export type MonitorConfig = {
	registry: { detectors: Detector[] };
	links: { plans: Plan[]; bindings: Binding[] };
	dashboard: {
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
export function useMonitor() {
	const [s, set] = useState<Status>({
		paused: false,
		health: {},
		values: {},
		errors: {},
	});
	useEffect(() => {
		let stop = false;
		let timer: number;
		async function poll() {
			try {
				const next = await command<Status>("status");
				if (!stop) set(next);
			} catch (e) {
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
	}, []);
	return s;
}
export function matrix(c: Config, s: Status) {
	const cols = new Map<string, Column>(),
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
			cols.set(
				id,
				c.dashboard.columns.find((x) => x.id === id) ?? {
					id,
					name: f.label + (suffix ? ` · ${suffix}` : ""),
					width: 140,
					hidden: false,
				},
			);
			row.set(id, { b, field: f });
		}
	}
	const order = c.dashboard.columns.map((x) => x.id);
	return {
		rows,
		cells,
		columns: Array.from(cols.values()).sort(
			(a, b) => index(a.id, order) - index(b.id, order),
		),
	};
}
