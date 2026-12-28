import { useState } from "react";
import { editShortcut as edit, type Model, report, useApp } from "./model";
import {
	type Binding,
	type Field,
	type Plan,
	type Scalar,
	scopeOf,
	useMonitor,
} from "./monitor";
import { Parameter } from "./Registry";
import { layout } from "./Circles";

const schedule = [
	["interval_ms", "检测间隔 ms", 100, 3600000],
	["debounce_count", "防抖次数", 1, 100],
	["gate", "帧差阈值", 0, 65025],
	["heartbeat_ms", "心跳 ms", 100, 3600000],
] as const;

export function sharedFields(fields: Field[], calibration?: string) {
	return fields.filter((f) => scopeOf(f, calibration) !== "local");
}
export function fromBinding(b: Binding, fields: Field[], name: string): Plan {
	const { detector_id, interval_ms, debounce_count, gate, heartbeat_ms } = b;
	const params: Plan["params"] = {};
	for (const f of fields) params[f.id] = b.params[f.id] ?? f.default ?? "";
	return {
		id: crypto.randomUUID(),
		name,
		detector_id,
		interval_ms,
		debounce_count,
		gate,
		heartbeat_ms,
		params,
	};
}
export function patch(target: Binding | Plan, data: FormData, fields: Field[]) {
	const keys: string[] = [];
	for (const [k] of schedule)
		if (data.has(`apply:${k}`)) {
			target[k] = Number(data.get(k));
			keys.push(k);
		}
	for (const f of fields) {
		if (
			scopeOf(f) === "local" ||
			("character_id" in target && target.plan_id && scopeOf(f) === "shared")
		)
			continue;
		const k = `p:${f.id}`;
		if (!data.has(`apply:${k}`)) continue;
		const v = data.get(k);
		const value: Scalar =
			f.type === "boolean"
				? !!v
				: ["number", "integer"].includes(f.type)
					? Number(v)
					: String(v);
		target.params[f.id] = value;
		keys.push(k);
	}
	if ("character_id" in target && target.plan_id)
		target.overrides = [...new Set([...(target.overrides ?? []), ...keys])];
	return keys.length;
}
export function Plans({ m }: { m: Model }) {
	const [id, set] = useState("");
	const detectors = m.config.registry.detectors;
	const d = detectors.find((x) => x.id === id) ?? detectors[0];
	if (!d)
		return (
			<div className="empty">
				<h2>还没有检测器</h2>
				<p>注册检测器后，就可以为多个角色设置共用的检测参数。</p>
				<button type="button" onClick={() => useApp.setState({ page: 8 })}>
					前往检测器管理
				</button>
			</div>
		);
	return <Group key={d.id} m={m} detector={d.id} onDetectorChange={set} />;
}
function Group({
	m,
	detector,
	onDetectorChange,
}: {
	m: Model;
	detector: string;
	onDetectorChange: (id: string) => void;
}) {
	const s = useMonitor();
	const desc = s.health[detector]?.description;
	const fields = sharedFields(desc?.parameters ?? [], desc?.calibration);
	const circle = desc?.parameters.find((f) => f.editor === "circles");
	const { links, roster } = m.config;
	const plans = links.plans.filter((p) => p.detector_id === detector);
	const rows = links.bindings.filter((b) => b.detector_id === detector);
	const [planId, change] = useState(""),
		[ids, pick] = useState<string[]>([]),
		[name, rename] = useState("");
	const plan = plans.find((p) => p.id === planId);
	const selected = rows.filter((b) => ids.includes(b.id));
	const members = rows.filter((b) => plan && b.plan_id === plan.id);
	const source = plan ?? selected[0];
	const linked = !plan && selected.some((b) => b.plan_id);
	const editable = fields.filter((f) => !linked || scopeOf(f) !== "shared");
	const label = (b: Binding) => {
		const c = roster.characters.find((c) => c.id === b.character_id);
		return [c?.name, c?.rois.find((r) => r.id === b.roi_id)?.name, b.alias]
			.filter(Boolean)
			.join(" / ");
	};
	function choose(id: string) {
		change(id);
		pick([]);
		rename("");
	}
	function join(b: Binding, p?: Plan) {
		b.plan_id = p?.id ?? "";
		b.overrides = [];
	}
	function compatible(b: Binding, p: Plan | Binding) {
		if (!circle?.count_from || !fields.some((f) => f.id === circle.count_from))
			return true;
		const pos = layout(b.params[circle.id]);
		const count = p.params[circle.count_from];
		return !pos || count === undefined || pos.circles.length === count;
	}
	return (
		<>
			<div className="line tools">
				<label>
					检测器
					<select
						value={detector}
						onChange={(e) => onDetectorChange(e.target.value)}
					>
						{m.config.registry.detectors.map((x) => (
							<option key={x.id} value={x.id}>
								{x.name}
							</option>
						))}
					</select>
				</label>
				<label>
					检测方案
					<select
						value={plan?.id ?? ""}
						onChange={(e) => choose(e.target.value)}
					>
						<option value="">批量修改 / 新建方案</option>
						{plans.map((p) => (
							<option key={p.id} value={p.id}>
								{p.name}
							</option>
						))}
					</select>
				</label>
				{plan && (
					<>
						<button
							type="button"
							onClick={() => pick(members.map((b) => b.id))}
						>
							选中成员 · {members.length}
						</button>
						<button
							type="button"
							onClick={() => {
								if (confirm("删除方案并保留所有角色当前参数？"))
									void edit((c) => {
										c.links.plans = c.links.plans.filter(
											(p) => p.id !== plan.id,
										);
										for (const b of c.links.bindings)
											if (b.plan_id === plan.id) join(b);
									}).then((ok) => {
										if (ok) choose("");
									});
							}}
						>
							删除方案
						</button>
					</>
				)}
			</div>
			<div className="panel gridScroll planList">
				<table aria-label="检测器关联">
					<thead>
						<tr>
							<th>
								<input
									aria-label="全选"
									type="checkbox"
									disabled={!rows.length}
									checked={!!rows.length && selected.length === rows.length}
									onChange={(e) =>
										pick(e.target.checked ? rows.map((b) => b.id) : [])
									}
								/>
							</th>
							<th>角色 / ROI</th>
							<th>方案</th>
							<th>间隔 ms</th>
							<th>防抖</th>
							<th>帧差</th>
							<th>心跳 ms</th>
						</tr>
					</thead>
					<tbody>
						{rows.map((b) => (
							<tr key={b.id}>
								<td>
									<input
										type="checkbox"
										aria-label={label(b)}
										checked={ids.includes(b.id)}
										onChange={(e) =>
											pick(
												e.target.checked
													? [...ids, b.id]
													: ids.filter((x) => x !== b.id),
											)
										}
									/>
								</td>
								<td>{label(b)}</td>
								<td>
									{plans.find((p) => p.id === b.plan_id)?.name ?? "独立"}
									{b.overrides?.length ? " · 自定义" : ""}
								</td>
								<td>{b.interval_ms}</td>
								<td>{b.debounce_count}</td>
								<td>{b.gate}</td>
								<td>{b.heartbeat_ms}</td>
							</tr>
						))}
						{!rows.length && (
							<tr>
								<td colSpan={7}>请在「ROI 设置」中为选区关联此检测器。</td>
							</tr>
						)}
					</tbody>
				</table>
			</div>
			{!desc && <p className="warning">等待检测器上线以读取参数定义。</p>}
			<div className="line tools">
				<small>已选 {selected.length} 项</small>
				{!plan && selected.length > 0 && (
					<>
						<input
							aria-label="方案名称"
							placeholder="方案名称"
							value={name}
							onChange={(e) => rename(e.target.value)}
						/>
						<button
							type="button"
							disabled={!desc || !name.trim()}
							onClick={() => {
								if (plans.some((p) => p.name === name.trim()))
									return report("方案名称已存在");
								const p = fromBinding(selected[0], fields, name.trim());
								if (selected.some((b) => !compatible(b, p)))
									return report("数量与已有标定冲突，请分组或先调整标定");
								if (
									!confirm(
										"以 " +
											label(selected[0]) +
											" 为基准创建方案，替换所选 " +
											selected.length +
											" 项的共享参数和原方案归属？",
									)
								)
									return;
								void edit((c) => {
									c.links.plans.push(p);
									for (const b of c.links.bindings)
										if (ids.includes(b.id)) join(b, p);
								}).then((ok) => {
									if (ok) choose(p.id);
								});
							}}
						>
							从首行创建并关联
						</button>
					</>
				)}
				{plan && (
					<button
						type="button"
						disabled={!selected.length || !desc}
						onClick={() => {
							if (selected.some((b) => !compatible(b, plan)))
								return report("数量与已有标定冲突，请先调整标定");
							if (
								confirm(
									"将所选 " +
										selected.length +
										" 项加入此方案，并恢复全部共享参数？",
								)
							)
								void edit((c) => {
									for (const b of c.links.bindings)
										if (ids.includes(b.id)) join(b, plan);
								});
						}}
					>
						加入 / 恢复继承
					</button>
				)}
				<button
					type="button"
					disabled={!selected.some((b) => b.plan_id)}
					onClick={() =>
						edit((c) => {
							for (const b of c.links.bindings) if (ids.includes(b.id)) join(b);
						})
					}
				>
					退出方案并保留值
				</button>
			</div>
			{source && (
				<form
					key={JSON.stringify([source, ids, fields])}
					className="panel planEditor"
					onSubmit={(e) => {
						e.preventDefault();
						const data = new FormData(e.currentTarget);
						void edit((c) => {
							const targets = plan
								? c.links.plans.filter((p) => p.id === plan.id)
								: c.links.bindings.filter((b) => ids.includes(b.id));
							if (
								!targets.length ||
								!targets.map((t) => patch(t, data, editable)).some(Boolean)
							) {
								report("请勾选要修改的字段");
								return false;
							}
							if (
								circle?.count_from &&
								data.has(`apply:p:${circle.count_from}`)
							) {
								const k = circle.count_from;
								if (
									plan
										? members.some(
												(b) =>
													!b.overrides?.includes(`p:${k}`) &&
													!compatible(b, targets[0]),
											)
										: targets.some(
												(t) => "character_id" in t && !compatible(t, t),
											)
								) {
									report("数量与已有圆环标定冲突，未保存");
									return false;
								}
							}
						}).then((ok) => {
							if (ok && !plan) pick([]);
						});
					}}
				>
					<div className="line setting">
						<strong>
							{plan
								? "编辑方案 · " +
									plan.name +
									"（全部 " +
									members.length +
									" 个成员，保留自定义项）"
								: `仅修改所选 ${selected.length} 项 · 方案成员将单独覆盖`}
						</strong>
					</div>
					<small>勾选要应用的字段。坐标、圆环、浮窗和启停状态始终独立。</small>
					{schedule.map(([k, title, min, max]) => (
						<div className="line setting" key={k}>
							<input
								aria-label={`应用${title}`}
								type="checkbox"
								name={`apply:${k}`}
							/>
							<label>
								{title}
								<input
									type="number"
									required
									min={min}
									max={max}
									step={k === "gate" ? "any" : 1}
									name={k}
									defaultValue={source[k]}
								/>
							</label>
						</div>
					))}
					{linked && fields.some((f) => scopeOf(f) === "shared") && (
						<small>已选方案成员，统一管理的参数请在对应方案中修改。</small>
					)}
					{editable.map((f) => (
						<div className="line setting" key={f.id}>
							<input
								aria-label={`应用${f.label}`}
								type="checkbox"
								name={`apply:p:${f.id}`}
							/>
							<Parameter f={f} v={source.params[f.id]} />
							{plan && (
								<small>
									{scopeOf(f) === "shared" ? "方案统一" : "允许角色覆盖"}
								</small>
							)}
						</div>
					))}
					<button type="submit" disabled={!desc} className="primary">
						{plan ? "更新整个方案" : "应用到所选关联"}
					</button>
				</form>
			)}
		</>
	);
}
