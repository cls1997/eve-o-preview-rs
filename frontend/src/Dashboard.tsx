import { useEffect } from "react";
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
function Grid({ m, s }: { m: Model; s: Status }) {
	const { rows, columns, cells } = matrix(m.config, s);
	const visible = columns.filter((x) => !x.hidden);
	if (!rows.length)
		return (
			<div className="hint">
				在「ROI 设置」中关联检测器后，这里会显示各角色的指标。
			</div>
		);
	return (
		<div className="gridScroll">
			<table className="metrics">
				<thead>
					<tr>
						<th>角色</th>
						{visible.map((x) => (
							<th style={{ minWidth: x.width, maxWidth: x.width }} key={x.id}>
								{x.name}
							</th>
						))}
					</tr>
				</thead>
				<tbody>
					{rows.map((p) => {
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
							<tr key={p.id} className={m.active === p.id ? "current" : ""}>
								<td>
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
								{visible.map((col) => {
									const cell = cells.get(p.id)?.get(col.id);
									if (!cell) return <td key={col.id}>—</td>;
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
function shift<T>(items: T[], i: number) {
	const a = items.slice();
	[a[i - 1], a[i]] = [a[i], a[i - 1]];
	return a;
}
export function DashboardSettings({ m }: { m: Model }) {
	const s = useMonitor();
	const { rows, columns } = matrix(m.config, s);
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
				<small>隐藏面板后继续检测</small>
			</div>
			<div className="panel">
				<Grid m={m} s={s} />
			</div>
			<h2>指标列 · 名称与宽度</h2>
			<div className="panel">
				{columns.map((x, i) => (
					<div className="line setting" key={x.id}>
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
						<button
							type="button"
							disabled={!i}
							onClick={() => save(shift(columns, i))}
						>
							上移
						</button>
					</div>
				))}
			</div>
			<h2>角色顺序</h2>
			<div className="panel">
				{rows.map((p, i) => (
					<div className="line setting" key={p.id}>
						<span className="grow">{p.name}</span>
						<button
							type="button"
							disabled={!i}
							onClick={() =>
								edit((c) => {
									c.dashboard.order = shift(
										rows.map((x) => x.id),
										i,
									);
								})
							}
						>
							上移
						</button>
					</div>
				))}
			</div>
		</>
	);
}
