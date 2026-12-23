import {
	Circle,
	CircleHelp,
	Pause,
	Play,
	Square,
	TriangleAlert,
} from "lucide-react";
import type { Field, Metric, Segment } from "./monitor";

export function eta(ms: number, compact: boolean, elapsed = 0) {
	if (ms === 0) return compact ? "✓" : "完成";
	const seconds = Math.ceil(Math.max(0, ms - Math.max(0, elapsed)) / 1000);
	if (!seconds) return "00:00";
	const h = Math.floor(seconds / 3600),
		m = Math.floor(seconds / 60) % 60,
		s = seconds % 60;
	const pad = (x: number) => String(x).padStart(2, "0");
	if (compact) return h ? `${h}h${pad(m)}` : m ? `${m}:${pad(s)}` : `${s}s`;
	return `${(h ? `${h}:` : "") + pad(m)}:${pad(s)}`;
}
const icons = new Map([
	["play", Play],
	["pause", Pause],
	["stop", Square],
	["warning", TriangleAlert],
	["unknown", CircleHelp],
]);
const names = { active: "运行", inactive: "停转", unknown: "未知" };
const short = new Intl.NumberFormat("en-US", {
	notation: "compact",
	maximumFractionDigits: 1,
});
function Segments({ items, show }: { items: Segment[]; show: boolean }) {
	const known = items.every((x) => x.state !== "unknown");
	return (
		<>
			<span className="hudParts">
				{items.map((x, i) => (
					<span
						key={x.id}
						className={`part ${x.state} ${x.severity}`}
						title={`#${i + 1} ${x.label} · ${names[x.state]} · 置信度 ${Math.round(x.confidence * 100)}%`}
					/>
				))}
			</span>
			{show && known && (
				<span className="partCount">
					{items.filter((x) => x.state === "active").length}/{items.length}
				</span>
			)}
		</>
	);
}
export function Value({
	field,
	metric,
	compact = false,
	show = true,
}: {
	field: Field;
	metric?: Metric;
	compact?: boolean;
	show?: boolean;
}) {
	if (
		!metric ||
		metric.value == null ||
		metric.severity === "unknown" ||
		metric.confidence < 0.5
	)
		return (
			<small title={`${field.label} · 未知`}>
				{field.type === "status" ? "?" : "—"}
			</small>
		);
	const v = metric.value,
		unit = field.unit ?? "";
	const state = field.states?.find((x) => x.id === v);
	const label =
		state?.label ??
		(typeof v === "boolean" ? (v ? "是" : "否") : String(v) + unit);
	const elapsed = metric.sample_ms ? Date.now() - metric.sample_ms : 0;
	let detail = metric.detail ?? label;
	let content: React.ReactNode = label;
	if (field.type === "segments" && typeof v === "object") {
		const items: Segment[] = Array.isArray(v)
			? v
			: Array.from({ length: v.total }, (_, i) => ({
					id: String(i),
					label: field.label,
					state: i < v.current ? "active" : "inactive",
					severity: metric.severity,
					confidence: metric.confidence,
				}));
		detail = items.map((x) => `${x.label} ${names[x.state]}`).join(" · ");
		content = <Segments items={items} show={!compact && show} />;
	} else if (field.type === "eta" && typeof v === "number") {
		detail = eta(v, false, elapsed);
		content = eta(v, compact, elapsed);
	} else if (field.type === "counter" && typeof v === "number") {
		detail =
			v.toLocaleString("en-US") +
			(field.max != null ? ` / ${field.max}` : "") +
			unit;
		content = compact
			? short.format(v).toLowerCase()
			: v.toLocaleString("en-US") +
				(show && field.max != null ? `/${field.max}` : "") +
				unit;
	} else if (field.type === "progress") {
		content = (
			<>
				<progress
					value={Number(v) - Number(field.min)}
					max={Number(field.max) - Number(field.min)}
				/>
				{!compact && show && <span>{label}</span>}
			</>
		);
	} else if (field.type === "status") {
		const Icon = icons.get(state?.icon ?? "") ?? Circle;
		content = (
			<>
				<Icon size={12} fill={Icon === Circle ? "currentColor" : "none"} />
				{(!compact || !field.states) && <span>{label}</span>}
			</>
		);
	}
	return (
		<span
			className={`metric hudValue ${field.type} ${metric.severity || "pending"}`}
			title={`${field.label} · ${detail} · 置信度 ${Math.round(metric.confidence * 100)}%`}
		>
			{content}
		</span>
	);
}
