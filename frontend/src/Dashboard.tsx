import { Menu } from "@tauri-apps/api/menu";
import { LogicalSize, PhysicalSize } from "@tauri-apps/api/dpi";
import type { CSSProperties } from "react";
import {
	Activity,
	ArrowLeftRight,
	Eye,
	EyeOff,
	GripVertical,
	Lock,
	Pause,
	Play,
	Unlock,
} from "lucide-react";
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
	columnWidth,
	dashboardSize,
	type Status,
	type Column,
} from "./monitor";
import "./monitor.css";
import "./hud.css";
import { Value } from "./HudValue";
export { Value };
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
function layout(m: Model, s: Status, editing: boolean) {
	const data = matrix(m.config, s),
		d = m.config.dashboard,
		compact = d.mode === "compact";
	const visible = data.columns
		.filter((x) => !x.hidden)
		.map((x) => ({
			...x,
			px: Math.max(
				editing ? 52 : 0,
				columnWidth(x, data.fields.get(x.id) as Field, compact),
			),
		}));
	const pilot = compact ? 88 : 108;
	const header = editing || d.header;
	return {
		...data,
		compact,
		pilot,
		visible,
		header,
		width: pilot + visible.reduce((total, x) => total + x.px, 0),
		height: (compact ? 18 : 22) * (data.rows.length + Number(header)),
	};
}
function Grid({
	m,
	s,
	editing = false,
}: {
	m: Model;
	s: Status;
	editing?: boolean;
}) {
	const { rows, columns, cells, visible, compact, pilot, width, header } =
		layout(m, s, editing);
	function resize(
		e: PointerEvent<HTMLButtonElement>,
		x: Column & { px: number },
	) {
		const start = e.clientX;
		const handle = e.currentTarget;
		handle.setPointerCapture(e.pointerId);
		handle.onpointerup = (event) => {
			handle.onpointerup = null;
			const px = Math.min(900, Math.max(20, x.px + event.clientX - start));
			void saveWidth(columns, x.id, compact, px);
		};
		handle.onpointercancel = () => {
			handle.onpointerup = null;
		};
	}
	const sort = useSorting(m, rows, columns, true);

	if (!rows.length)
		return (
			<div className="hint">
				在「ROI 设置」中关联检测器后，这里会显示各角色的指标。
			</div>
		);
	return (
		<div
			className="gridScroll"
			onScroll={(e) =>
				e.currentTarget.classList.toggle(
					"scrolling",
					e.currentTarget.scrollLeft > 0,
				)
			}
		>
			<table
				className={compact ? "metrics compact" : "metrics"}
				data-sort-root=""
				style={{ width }}
			>
				<colgroup>
					<col style={{ width: pilot }} />
					{visible.map((x) => (
						<col key={x.id} style={{ width: x.px }} />
					))}
				</colgroup>
				{header && (
					<thead>
						<tr>
							<th>角色</th>
							{visible.map((x, i) => (
								<th {...sort.target("column", i)} title={x.name} key={x.id}>
									{editing && sort.grip("column", i, x.name)}
									{x.name}
									{editing && !m.config.dashboard.locked && (
										<button
											className="resizeColumn"
											type="button"
											aria-label={`拖动调节列宽 ${x.name}`}
											onPointerDown={(e) => resize(e, x)}
										/>
									)}
								</th>
							))}
						</tr>
					</thead>
				)}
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
								className={
									m.active === p.id ? "current" : !client ? "disconnected" : ""
								}
							>
								<td>
									<div className="hudPilot">
										{editing && sort.grip("row", i, p.name)}
										<button
											type="button"
											title={
												p.name +
												(offline
													? ` · ${offline}`
													: problems.length
														? " · 检测器离线"
														: "")
											}
											disabled={!client}
											onClick={(e) => {
												if (!e.altKey) void action(p.id);
											}}
										>
											{p.name}
										</button>
										{(offline || problems.length > 0) && (
											<small title={offline || "检测器离线"}>
												{compact ? "·" : offline || "检测器离线"}
											</small>
										)}
									</div>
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
											title={
												reason ||
												(r?.age != null
													? `${Math.round(r.age / 1000)} 秒前更新`
													: "等待数据")
											}
										>
											{reason ? (
												<small>{compact ? "—" : reason}</small>
											) : (
												<Value
													compact={compact}
													show={col.show_value}
													field={field}
													metric={r?.metrics[field.id]}
												/>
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
function saveWidth(
	columns: Column[],
	id: string,
	compact: boolean,
	width: number,
) {
	return edit((c) => {
		if (c.dashboard.locked) return false;
		const col = c.dashboard.columns.find((x) => x.id === id);
		const target = col ?? columns.find((x) => x.id === id);
		if (!target) return false;
		const next = { ...target, [compact ? "compact_width" : "width"]: width };
		if (col) Object.assign(col, next);
		else
			c.dashboard.columns = [
				...columns.map((x) => (x.id === id ? next : x)),
				...c.dashboard.columns.filter(
					(x) => !columns.some((y) => y.id === x.id),
				),
			];
	});
}
function enableAutoFit() {
	return edit((c) => {
		const d = c.dashboard;
		if (d.mode === "compact") d.compact_auto_fit = true;
		else d.auto_fit = true;
	});
}
function toggleMode() {
	return edit((c) => {
		c.dashboard.mode = c.dashboard.mode === "compact" ? "standard" : "compact";
	});
}
function Controls({ m, s, count }: { m: Model; s: Status; count: number }) {
	const d = m.config.dashboard;
	const status = m.paused
		? "全局捕获已暂停"
		: s.paused
			? "监控已暂停"
			: count
				? `已关联 ${count} 个角色`
				: "未关联检测器";
	return (
		<div className="line tools">
			<span className={`line grow ${m.paused || s.paused ? "warning" : ""}`}>
				<Activity size={16} /> {status}
			</span>
			<button
				type="button"
				title="只暂停检测任务，不影响浮窗预览"
				onClick={() => command("pause").catch(report)}
			>
				{s.paused ? <Play size={14} /> : <Pause size={14} />}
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
				{d.locked ? <Unlock size={14} /> : <Lock size={14} />}
				{d.locked ? "解锁面板" : "锁定面板"}
			</button>
			<button
				type="button"
				className={d.visible ? "" : "primary"}
				onClick={() => action("dashboard")}
			>
				{d.visible ? <EyeOff size={14} /> : <Eye size={14} />}
				{d.visible ? "隐藏面板" : "显示面板"}
			</button>
		</div>
	);
}
function Opacity({ value }: { value: number }) {
	const [opacity, setOpacity] = useState(value);
	const save = () => {
		if (opacity !== value)
			void edit((c) => {
				c.dashboard.opacity = opacity;
			});
	};
	return (
		<label>
			背景
			<input
				aria-label="背景不透明度"
				type="range"
				min={0}
				max={100}
				value={opacity}
				onChange={(e) => setOpacity(Number(e.target.value))}
				onPointerUp={save}
				onBlur={save}
			/>
			<span className="opacityValue">{opacity}%</span>
		</label>
	);
}
function Floating({ m, s, message }: { m: Model; s: Status; message: string }) {
	const d = m.config.dashboard;
	const [editMode, setEditMode] = useState(false);
	const editing = editMode && !d.locked;
	const grid = layout(m, s, editing);
	const { manual, width, height } = dashboardSize(
		d,
		grid.width,
		grid.height,
		grid.rows.length > 0,
	);
	const ready =
		manual ||
		m.config.links.bindings.every(
			(b) =>
				!m.config.registry.detectors.some(
					(x) => x.id === b.detector_id && x.enabled,
				) ||
				s.health[b.detector_id]?.description ||
				s.health[b.detector_id]?.error ||
				s.errors[b.id],
		);
	const [dpi, setDpi] = useState(window.devicePixelRatio);
	useEffect(() => {
		const resize = () => setDpi(window.devicePixelRatio);
		window.addEventListener("resize", resize);
		return () => window.removeEventListener("resize", resize);
	}, []);
	useEffect(() => {
		if (!ready || dpi <= 0) return;
		const size = manual
			? new PhysicalSize(width, height)
			: new LogicalSize(width, height);
		void getCurrentWindow().setSize(size).catch(report);
	}, [width, height, manual, ready, dpi]);
	useEffect(() => {
		if (d.locked) setEditMode(false);
	}, [d.locked]);
	async function menu() {
		const popup = await Menu.new({
			items: [
				{
					text: grid.compact ? "切换到 A 标准紧凑" : "切换到 C 极限紧凑",
					action: () => void toggleMode(),
				},
				{
					text: manual ? "适应内容（恢复自动）" : "适应内容（自动）",
					enabled: manual,
					action: () => void enableAutoFit(),
				},
				{
					text: d.header ? "隐藏表头" : "显示表头",
					action: () =>
						void edit((c) => {
							c.dashboard.header = !d.header;
						}),
				},
				{
					text: editing ? "退出编辑" : "编辑排序和列宽",
					enabled: !d.locked,
					action: () => setEditMode(!editing),
				},
				{
					text: d.locked ? "解锁面板" : "锁定面板",
					action: () =>
						void edit((c) => {
							c.dashboard.locked = !d.locked;
						}),
				},
				{
					text: s.paused ? "恢复监控" : "暂停监控",
					action: () => void command("pause").catch(report),
				},
				{ text: "隐藏面板", action: () => void action("dashboard") },
			],
		});
		try {
			await popup.popup();
		} finally {
			await popup.close();
		}
	}
	return (
		<div
			role="application"
			aria-label="状态监控"
			className="board"
			style={{ "--hud-alpha": d.opacity / 100 } as CSSProperties}
			onContextMenu={(e) => {
				e.preventDefault();
				void menu().catch(report);
			}}
			onPointerDownCapture={(e) => {
				if (e.altKey && e.button === 0 && !d.locked) {
					e.preventDefault();
					e.stopPropagation();
					void getCurrentWindow().startDragging().catch(report);
				}
			}}
		>
			{message && <small>{message}</small>}
			<Grid m={m} s={s} editing={editing} />
		</div>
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
	return m ? <Floating m={m} s={s} message={message} /> : null;
}
export function DashboardSettings({ m }: { m: Model }) {
	const s = useMonitor();
	const [tab, setTab] = useState(0);
	const { rows, columns, fields } = matrix(m.config, s);
	const d = m.config.dashboard,
		compact = d.mode === "compact";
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
			<Controls m={m} s={s} count={rows.length} />
			<div className="panel">
				<div className="line hudTools">
					<button type="button" title="切换紧凑模式" onClick={toggleMode}>
						{compact ? "C 极限紧凑" : "A 标准紧凑"} <ArrowLeftRight size={14} />
					</button>
					<label title="编辑时始终显示表头">
						<input
							type="checkbox"
							checked={d.header}
							onChange={() =>
								edit((c) => {
									c.dashboard.header = !d.header;
								})
							}
						/>
						浮窗表头
					</label>
					<Opacity key={d.opacity} value={d.opacity} />
					<div className="grow" />
					{(compact ? d.compact_auto_fit : d.auto_fit) ? (
						<small>尺寸自动适应</small>
					) : (
						<button type="button" onClick={enableAutoFit}>
							恢复自动适应
						</button>
					)}
				</div>
				{rows.length ? (
					<div className="hudPreview">
						<Grid m={m} s={s} editing={!d.locked} />
					</div>
				) : (
					<div className="line hint">
						<span className="grow">
							为角色的 ROI 关联检测器后，这里会显示监控指标。
						</span>
						<button type="button" onClick={() => useApp.setState({ page: 1 })}>
							前往 ROI 设置
						</button>
					</div>
				)}
			</div>
			{rows.length > 0 && (
				<>
					<small className="hudHint">
						{d.locked
							? "面板已锁定。解锁后可以移动面板、排序和调整列宽。"
							: "拖动手柄或按方向键排序，拖动表头右边缘调宽。在浮窗上右键打开菜单，按住 Alt 拖动可移动面板。"}
					</small>
					<div className="tabs hudTabs">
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
						{tab === 0 && columns.length > 0 && (
							<button
								type="button"
								disabled={d.locked}
								onClick={() =>
									save(
										columns.map((x) => ({
											...x,
											[compact ? "compact_width" : "width"]: 0,
										})),
									)
								}
							>
								恢复推荐列宽
							</button>
						)}
					</div>
				</>
			)}
			<div data-sort-root="" hidden={tab !== 0 || !rows.length}>
				<div className="panel">
					{!columns.length && (
						<div className="hint">
							暂未收到指标定义，请检查关联的检测器是否已启用并在线。
						</div>
					)}
					{columns.map((x, i) => (
						<div
							className="line setting"
							key={x.id}
							{...sort.target("column", i)}
						>
							{sort.grip("column", i, x.name)}
							<input
								aria-label={`显示列 ${x.name}`}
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
								aria-label={`列名 ${x.name}`}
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
								aria-label={`列宽 ${x.name}`}
								type="number"
								disabled={d.locked}
								key={d.mode + String(x.width) + String(x.compact_width)}
								min={20}
								max={900}
								defaultValue={columnWidth(
									x,
									fields.get(x.id) as Field,
									compact,
								)}
								onBlur={(e) => {
									if (
										e.target.validity.valid &&
										e.target.value &&
										+e.target.value !==
											columnWidth(x, fields.get(x.id) as Field, compact)
									)
										void saveWidth(columns, x.id, compact, +e.target.value);
								}}
							/>{" "}
							px
							{!compact &&
								["counter", "progress", "segments"].includes(
									(fields.get(x.id) as Field).type,
								) && (
									<label>
										<input
											type="checkbox"
											aria-label={`附加数值 ${x.name}`}
											checked={x.show_value !== false}
											onChange={() =>
												save(
													columns.map((y) =>
														y === x
															? { ...y, show_value: x.show_value === false }
															: y,
													),
												)
											}
										/>
										附加数值
									</label>
								)}
						</div>
					))}
				</div>
			</div>
			<div data-sort-root="" hidden={tab !== 1 || !rows.length}>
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
