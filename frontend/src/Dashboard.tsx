import { GripVertical } from "lucide-react";
import { useEffect, useState, type PointerEvent } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
	action,
	editShortcut as edit,
	refresh,
	report,
	useApp,
	type Model,
} from "./model";
import {
	command,
	matrix,
	useMonitor,
	type Field,
	type Metric,
	type Status,
	type Column,
} from "./monitor";
import "./monitor.css";
export function Value({ field, metric }: { field: Field; metric?: Metric }) {
	if (!metric || metric.severity === "unknown") return <small>未知</small>;
	const v = metric.value;
	return (
		<span
			className={`metric ${metric.severity || "pending"}`}
			title={`置信度 ${Math.round(metric.confidence * 100)}%`}
		>
			{field.type === "status" && "● "}
			{field.type === "progress" && (
				<progress
					value={Number(v) - Number(field.min)}
					max={Number(field.max) - Number(field.min)}
				/>
			)}
			{typeof v === "boolean" ? (v ? "是" : "否") : String(v)}
			{field.unit}
		</span>
	);
}
export function moveSlots<T>(
	items: T[],
	slots: number[],
	from: number,
	to: number,
) {
	if (from === to || slots[from] === undefined || slots[to] === undefined)
		return items;
	const selected = slots.map((i) => items[i]);
	selected.splice(to, 0, ...selected.splice(from, 1));
	const result = items.slice();
	slots.forEach((slot, i) => {
		result[slot] = selected[i];
	});
	return result;
}
function saveColumns(next: Column[]) {
	return edit((c) => {
		if (c.dashboard.locked) return false;
		const stored = new Map(c.dashboard.columns.map((x) => [x.id, x]));
		c.dashboard.columns = [
			...next.map((x) => stored.get(x.id) ?? x),
			...c.dashboard.columns.filter((x) => !next.some((y) => y.id === x.id)),
		];
	});
}
function useSorting(
	m: Model,
	rows: { id: string }[],
	columns: Column[],
	grid: boolean,
) {
	const [drag, setDrag] = useState<{
		kind: string;
		from: number;
		to: number;
		pointer: number;
		signature: string;
	}>();
	const locked = m.config.dashboard.locked;
	const slots = columns.flatMap((x, i) => (grid && x.hidden ? [] : [i]));
	const signature = JSON.stringify([
		rows.map((x) => x.id),
		slots.map((i) => columns[i].id),
	]);
	useEffect(() => {
		if (locked || drag?.signature !== signature) setDrag(undefined);
	}, [locked, signature, drag?.signature]);
	function target(kind: string, index: number) {
		const active = drag?.kind === kind ? drag : undefined;
		return {
			"data-sort-kind": kind,
			"data-index": index,
			"data-drop":
				active?.to === index && index !== active.from
					? index > active.from
						? "after"
						: "before"
					: undefined,
		};
	}
	function grip(kind: "row" | "column", index: number, name: string) {
		if (locked) return null;
		const title = `拖动排序 · ${name}`;
		function hit(e: PointerEvent<HTMLButtonElement>) {
			const root = e.currentTarget.closest("[data-sort-root]");
			const el = document
				.elementFromPoint(e.clientX, e.clientY)
				?.closest<HTMLElement>(`[data-sort-kind="${kind}"]`);
			return el && el.closest("[data-sort-root]") === root
				? Number(el.dataset.index)
				: -1;
		}
		function move(to: number) {
			if (to < 0 || to === index) return;
			if (kind === "column")
				void saveColumns(moveSlots(columns, slots, index, to));
			else
				void edit((c) => {
					if (c.dashboard.locked) return false;
					const ids = rows.map((x) => x.id);
					c.dashboard.order = [
						...moveSlots(
							ids,
							ids.map((_, i) => i),
							index,
							to,
						),
						...c.dashboard.order.filter((id) => !ids.includes(id)),
					];
				});
		}
		return (
			<button
				type="button"
				className="sortGrip"
				title={title}
				aria-label={title}
				onKeyDown={(e) => {
					if (e.key === "Escape") {
						setDrag(undefined);
						return;
					}
					const horizontal = grid && kind === "column";
					const step =
						e.key === (horizontal ? "ArrowLeft" : "ArrowUp")
							? -1
							: e.key === (horizontal ? "ArrowRight" : "ArrowDown")
								? 1
								: 0;
					if (step) {
						e.preventDefault();
						if (index + step < (kind === "row" ? rows.length : slots.length))
							move(index + step);
					}
				}}
				onPointerDown={(e) => {
					if (e.button !== 0 || !e.isPrimary) return;
					e.currentTarget.setPointerCapture(e.pointerId);
					setDrag({
						kind,
						from: index,
						to: index,
						pointer: e.pointerId,
						signature,
					});
				}}
				onPointerMove={(e) => {
					if (drag?.pointer !== e.pointerId) return;
					const to = hit(e);
					if (to !== drag.to) setDrag({ ...drag, to });
				}}
				onLostPointerCapture={() => setDrag(undefined)}
				onPointerUp={(e) => {
					if (drag?.pointer === e.pointerId && drag.signature === signature)
						move(hit(e));
					setDrag(undefined);
				}}
			>
				<GripVertical size={14} />
			</button>
		);
	}
	return { target, grip };
}
function Grid({ m, s }: { m: Model; s: Status }) {
	const { rows, columns, cells } = matrix(m.config, s);
	const sort = useSorting(m, rows, columns, true);
	const visible = columns.filter((x) => !x.hidden);
	if (!rows.length)
		return (
			<div className="hint">
				在「ROI 设置」中关联检测器后，这里会显示各角色的指标。
			</div>
		);
	return (
		<div className="gridScroll">
			<table className="metrics" data-sort-root="">
				<thead>
					<tr>
						<th>角色</th>
						{visible.map((x, i) => (
							<th
								{...sort.target("column", i)}
								style={{ minWidth: x.width, maxWidth: x.width }}
								key={x.id}
							>
								{sort.grip("column", i, x.name)}
								{x.name}
							</th>
						))}
					</tr>
				</thead>
				<tbody>
					{rows.map((p, i) => {
						const client = m.clients.find((x) => x.id === p.id && !x.conflict);
						const offline = !client
							? "离线"
							: client.source.minimized
								? "已最小化"
								: m.paused || s.paused
									? "已暂停"
									: "";
						const problems = m.config.links.bindings.filter(
							(b) =>
								b.character_id === p.id &&
								b.enabled &&
								!s.health[b.detector_id]?.pid,
						);
						return (
							<tr
								{...sort.target("row", i)}
								key={p.id}
								className={m.active === p.id ? "current" : ""}
							>
								<td>
									{sort.grip("row", i, p.name)}
									<button
										type="button"
										disabled={!client}
										onClick={() => action(p.id)}
									>
										{p.name}
									</button>
									<small>
										{offline || (problems.length ? "检测器离线" : "")}
									</small>
								</td>
								{visible.map((col, j) => {
									const cell = cells.get(p.id)?.get(col.id);
									if (!cell)
										return (
											<td {...sort.target("column", j)} key={col.id}>
												—
											</td>
										);
									const { b, field } = cell;
									const r = s.values[b.id];
									const reason =
										offline ||
										(!b.enabled ? "已停用" : "") ||
										s.errors[b.id] ||
										s.health[b.detector_id]?.error ||
										r?.error;
									return (
										<td
											{...sort.target("column", j)}
											key={col.id}
											style={{ maxWidth: col.width }}
											title={
												reason ||
												(r?.age != null
													? `${Math.round(r.age / 1000)} 秒前更新`
													: "等待数据")
											}
										>
											{reason ? (
												<small>{reason}</small>
											) : (
												<Value field={field} metric={r?.metrics[field.id]} />
											)}
										</td>
									);
								})}
							</tr>
						);
					})}
				</tbody>
			</table>
		</div>
	);
}
function Controls({ m, s }: { m: Model; s: Status }) {
	const d = m.config.dashboard;
	return (
		<>
			<button type="button" onClick={() => command("pause").catch(report)}>
				{s.paused ? "恢复监控" : "暂停监控"}
			</button>
			<button
				type="button"
				onClick={() =>
					edit((c) => {
						c.dashboard.locked = !d.locked;
					})
				}
			>
				{d.locked ? "解锁" : "锁定"}
			</button>
			<button type="button" onClick={() => action("dashboard")}>
				{d.visible ? "隐藏" : "显示面板"}
			</button>
		</>
	);
}
export default function Dashboard() {
	const { model: m, message } = useApp();
	const s = useMonitor();
	useEffect(() => {
		const read = () => refresh().catch(report);
		void read();
		const id = setInterval(read, 400);
		return () => clearInterval(id);
	}, []);
	if (!m) return null;
	return (
		<div className="board">
			<div className="line">
				<strong
					className="grow"
					onPointerDown={(e) => {
						if (e.button === 0 && !m.config.dashboard.locked)
							void getCurrentWindow().startDragging().catch(report);
					}}
				>
					状态监控
				</strong>
				<Controls m={m} s={s} />
			</div>
			{message && <small>{message}</small>}
			<Grid m={m} s={s} />
		</div>
	);
}
export function DashboardSettings({ m }: { m: Model }) {
	const s = useMonitor();
	const [tab, setTab] = useState(0);
	const { rows, columns } = matrix(m.config, s);
	const sort = useSorting(m, rows, columns, false);
	const save = (next: Column[]) =>
		edit((c) => {
			c.dashboard.columns = [
				...next,
				...c.dashboard.columns.filter((x) => !next.some((y) => y.id === x.id)),
			];
		});
	return (
		<>
			<div className="line tools">
				<Controls m={m} s={s} />
				<span className="grow" />
				<small className={s.paused ? "warning" : "normal"}>
					{s.paused ? "监控已暂停" : "监控已开启"}
				</small>
			</div>
			<div className="panel">
				<Grid m={m} s={s} />
			</div>
			<small>
				{m.config.dashboard.locked
					? "面板已锁定，解锁后可排序"
					: "拖动角色名或列名前的手柄排序，也可选中手柄后使用方向键。"}
			</small>
			<div className="tabs">
				{["指标显示", "角色顺序"].map((name, i) => (
					<button
						key={name}
						type="button"
						aria-pressed={tab === i}
						onClick={() => setTab(i)}
					>
						{name}
					</button>
				))}
			</div>
			<div data-sort-root="" hidden={tab !== 0}>
				<div className="panel">
					{columns.map((x, i) => (
						<div
							className="line setting"
							key={x.id}
							{...sort.target("column", i)}
						>
							{sort.grip("column", i, x.name)}
							<input
								aria-label="显示列"
								type="checkbox"
								checked={!x.hidden}
								onChange={() =>
									save(
										columns.map((y) =>
											y === x ? { ...x, hidden: !x.hidden } : y,
										),
									)
								}
							/>
							<input
								aria-label="列名"
								defaultValue={x.name}
								onBlur={(e) => {
									if (e.target.value !== x.name)
										void save(
											columns.map((y) =>
												y === x ? { ...x, name: e.target.value } : y,
											),
										);
								}}
							/>
							<input
								aria-label="列宽"
								type="number"
								min={60}
								max={900}
								defaultValue={x.width}
								onBlur={(e) => {
									if (e.target.validity.valid && +e.target.value !== x.width)
										void save(
											columns.map((y) =>
												y === x ? { ...x, width: +e.target.value } : y,
											),
										);
								}}
							/>{" "}
							px
						</div>
					))}
				</div>
			</div>
			<div data-sort-root="" hidden={tab !== 1}>
				<div className="panel">
					{rows.map((p, i) => (
						<div className="line setting" key={p.id} {...sort.target("row", i)}>
							{sort.grip("row", i, p.name)}
							<span className="grow">{p.name}</span>
						</div>
					))}
				</div>
			</div>
		</>
	);
}
