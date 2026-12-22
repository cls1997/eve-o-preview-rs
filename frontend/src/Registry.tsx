import { useId, useState, useEffect } from "react";
import { editShortcut as edit, report, type Model } from "./model";
import { Value } from "./Dashboard";
import { Circles, layout, type Layout, type Frame } from "./Circles";
import {
	command,
	useMonitor,
	type Binding,
	type Plan,
	scopeOf,
	type Detector,
	type Field,
	type Scalar,
	type Metric,
	type Status,
} from "./monitor";

export function Registry({ m }: { m: Model }) {
	const s = useMonitor();
	const [draft, set] = useState<Detector>();
	const list = m.config.registry.detectors;
	return (
		<>
			<div className="line tools">
				<button
					type="button"
					className="primary"
					onClick={() =>
						set({
							id: crypto.randomUUID(),
							name: "",
							command: "uv",
							args: ["run", "main.py"],
							working_directory: "",
							timeout_ms: 2000,
							enabled: false,
						})
					}
				>
					注册检测器
				</button>
				<small>仅启用可信的本地程序。启用后会运行命令并读取关联的 ROI。</small>
			</div>
			{draft && (
				<form
					key={draft.id}
					className="panel monitorForm"
					onSubmit={async (e) => {
						e.preventDefault();
						const data = new FormData(e.currentTarget);
						try {
							const args = JSON.parse(String(data.get("args")));
							if (
								!Array.isArray(args) ||
								args.some((x) => typeof x !== "string")
							)
								throw Error("参数应为 JSON 字符串数组");
							const item = {
								...draft,
								args,
								name: String(data.get("name")),
								command: String(data.get("command")),
								working_directory: String(data.get("dir")),
								timeout_ms: Number(data.get("timeout")),
							};
							if (
								await edit((c) => {
									const a = c.registry.detectors;
									const i = a.findIndex((x) => x.id === item.id);
									if (i < 0) a.push(item);
									else a[i] = item;
								})
							)
								set(undefined);
						} catch (err) {
							report(err);
						}
					}}
				>
					<label>
						名称
						<input name="name" required defaultValue={draft.name} />
					</label>
					<label>
						命令
						<input name="command" required defaultValue={draft.command} />
					</label>
					<label>
						参数数组
						<input name="args" defaultValue={JSON.stringify(draft.args)} />
					</label>
					<label>
						工作目录
						<input
							name="dir"
							size={38}
							placeholder="检测器项目绝对路径"
							defaultValue={draft.working_directory}
						/>
					</label>
					<label>
						超时 ms
						<input
							name="timeout"
							required
							type="number"
							min={100}
							max={120000}
							defaultValue={draft.timeout_ms}
						/>
					</label>
					<button type="submit" className="primary">
						保存
					</button>
					<button type="button" onClick={() => set(undefined)}>
						取消
					</button>
				</form>
			)}
			{!list.length && (
				<p className="hint">注册后启用检测器，再前往「ROI 设置」添加关联。</p>
			)}
			{list.map((d) => {
				const h = s.health[d.id],
					desc = h?.description;
				const links = m.config.links.bindings.filter(
					(b) => b.detector_id === d.id,
				);
				return (
					<section className="panel monitorForm" key={d.id}>
						<strong className="grow">
							{d.name}　{desc?.version}
						</strong>
						<span className={h?.pid ? "normal" : "warning"}>
							{!d.enabled
								? "已停用"
								: h?.pid
									? `在线 · PID ${h.pid}`
									: h?.error || "正在连接"}
						</span>
						<button
							type="button"
							onClick={() =>
								edit((c) => {
									const item = c.registry.detectors.find((x) => x.id === d.id);
									if (item) item.enabled = !item.enabled;
								})
							}
						>
							{d.enabled ? "停用" : "启用"}
						</button>
						<button
							type="button"
							disabled={!d.enabled}
							onClick={() => command("restart", d.id).catch(report)}
						>
							重启
						</button>
						<button type="button" onClick={() => set(d)}>
							编辑
						</button>
						<button
							type="button"
							onClick={() => {
								if (
									confirm(
										"删除 " +
											d.name +
											" 和 " +
											links.length +
											" 个关联及该检测器的全部方案？保留所有 ROI。",
									)
								) {
									set(undefined);
									void edit((c) => {
										c.links.plans = c.links.plans.filter(
											(p) => p.detector_id !== d.id,
										);
										c.registry.detectors = c.registry.detectors.filter(
											(x) => x.id !== d.id,
										);
										c.links.bindings = c.links.bindings.filter(
											(x) => x.detector_id !== d.id,
										);
									});
								}
							}}
						>
							删除
						</button>
						<small style={{ width: "100%" }}>
							{desc?.name} {desc?.description} · {links.length} 个关联
						</small>
						{h && (
							<>
								<small>
									请求 {h.requests}　失败 {h.failures}　超时 {h.timeouts}　重启{" "}
									{h.restarts}　平均{" "}
									{Math.round(h.total_ms / (h.requests || 1))} ms　跳过{" "}
									{Math.round((h.skipped * 100) / (h.samples || 1))}%
								</small>
								<details>
									<summary>进程日志与能力声明</summary>
									<pre>{h.log.join("")}</pre>
									<pre>{JSON.stringify(desc, null, 2)}</pre>
								</details>
							</>
						)}
					</section>
				);
			})}
		</>
	);
}
export function Parameter({
	f,
	v,
	inputName,
}: {
	f: Field;
	v?: Scalar;
	inputName?: string;
}) {
	const inputId = useId();
	const value = v ?? f.default;
	const name = inputName ?? `p:${f.id}`;
	return (
		<label htmlFor={inputId}>
			{f.label}
			{f.type === "enum" ? (
				<select id={inputId} name={name} defaultValue={String(value)}>
					{f.options?.map((x) => (
						<option key={x}>{x}</option>
					))}
				</select>
			) : f.type === "boolean" ? (
				<input
					id={inputId}
					name={name}
					type="checkbox"
					defaultChecked={Boolean(value)}
				/>
			) : (
				<input
					id={inputId}
					name={name}
					required={f.type !== "string"}
					type={f.type === "string" ? "text" : "number"}
					min={f.min}
					max={f.max}
					step={f.type === "integer" ? 1 : "any"}
					defaultValue={String(value)}
				/>
			)}
		</label>
	);
}
type Debug = {
	request?: { params: unknown; image: Frame };
	response?: {
		metrics?: Metric[];
		calibration?: unknown;
		suggestion?: unknown;
	};
	error?: string;
};
const timing = [
	["interval_ms", "间隔 ms", 100, 3600000],
	["debounce_count", "防抖次数", 1, 100],
	["gate", "帧差阈值 · 0 关闭", 0, 65025],
	["heartbeat_ms", "心跳 ms", 100, 3600000],
] as const;
export function ScopedInput({
	field,
	value,
	shared,
	linked,
	override,
	toggle,
	calibration,
	inputName,
}: {
	field: Field;
	value?: Scalar;
	shared?: Scalar;
	linked: boolean;
	override: boolean;
	toggle: () => void;
	calibration?: string;
	inputName?: string;
}) {
	const scope = scopeOf(field, calibration);
	const inherited =
		linked && (scope === "shared" || (scope === "overridable" && !override));
	const effective = shared ?? field.default;
	return (
		<div className="scopeRow">
			{inherited ? (
				<span>
					{field.label}　
					<b>
						{typeof effective === "boolean"
							? effective
								? "开"
								: "关"
							: String(effective ?? "")}
					</b>
				</span>
			) : (
				<Parameter f={field} v={value ?? shared} inputName={inputName} />
			)}
			{scope === "local" ? (
				<small>角色独立</small>
			) : linked ? (
				<label>
					<input
						type="checkbox"
						aria-label={`${field.label} 继承方案`}
						checked={inherited}
						disabled={scope === "shared"}
						onChange={toggle}
					/>
					{scope === "shared" ? "方案统一" : "继承方案"}
				</label>
			) : null}
		</div>
	);
}
function Link({
	b,
	d,
	s,
	plan,
}: {
	b: Binding;
	d: Detector;
	s: Status;
	plan?: Plan;
}) {
	const [keys, setKeys] = useState(() => new Set(b.overrides));
	function toggle(k: string) {
		setKeys((old) => {
			const next = new Set(old);
			if (next.has(k)) next.delete(k);
			else next.add(k);
			return next;
		});
	}

	const h = s.health[d.id],
		desc = h?.description;
	const [testing, test] = useState(false),
		[debug, set] = useState<Debug>();
	const [draft, adjust] = useState<Layout | null>();
	const editor = desc?.parameters.find(
		(f) => f.type === "string" && f.editor === "circles",
	);
	const frame = debug?.request?.image;
	const shown =
		draft === undefined
			? (layout(debug?.response?.calibration, frame) ??
				layout(editor && b.params[editor.id]))
			: (draft ?? undefined);
	useEffect(() => {
		if (!testing) return;
		let cancelled = false,
			timer = 0;
		const end = Date.now() + Math.max(10000, d.timeout_ms * 3);
		async function poll() {
			try {
				const v = await command<Debug>("debug", b.id);
				if (cancelled) return;
				if (v || Date.now() > end) {
					set(v || { error: "未收到调试结果，请检查抓帧与进程状态" });
					test(false);
				} else timer = window.setTimeout(poll, 250);
			} catch (e) {
				report(e);
				test(false);
			}
		}
		void poll();
		return () => {
			cancelled = true;
			clearTimeout(timer);
		};
	}, [b.id, d.timeout_ms, testing]);
	return (
		<form
			className="monitorForm"
			onSubmit={async (e) => {
				e.preventDefault();
				const data = new FormData(e.currentTarget);
				const params: Binding["params"] = desc ? {} : b.params;
				for (const f of desc?.parameters ?? []) {
					const scope = scopeOf(f, desc?.calibration);
					if (
						plan &&
						(scope === "shared" ||
							(scope === "overridable" && !keys.has(`p:${f.id}`)))
					) {
						params[f.id] = plan.params[f.id] ?? f.default ?? "";
						continue;
					}
					const v = data.get(`p:${f.id}`);
					params[f.id] =
						f.type === "boolean"
							? !!v
							: ["number", "integer"].includes(f.type)
								? Number(v)
								: String(v);
				}
				if (editor && shown) {
					if (
						editor.count_from &&
						params[editor.count_from] !== shown.circles.length
					)
						return report("数量已改变，请先清除固定位置，再保存并重新测试");
					if (
						(frame &&
							(frame.width !== shown.width || frame.height !== shown.height)) ||
						shown.circles.some(
							([x, y, r]) =>
								r < (editor.min_radius ?? 1) ||
								r > (editor.max_radius ?? Infinity) ||
								Math.min(x, y, shown.width - 1 - x, shown.height - 1 - y) <
									r * (editor.margin ?? 1),
						)
					)
						return report("圆环超出当前选区或半径范围，请微调或重新定位");
				}
				await edit((c) => {
					const a = c.links.bindings.find((x) => x.id === b.id);
					if (!a) return false;
					a.params = params;
					a.alias = String(data.get("alias")).trim();
					for (const [k] of timing)
						a[k] = plan && !keys.has(k) ? plan[k] : Number(data.get(k));
					a.overrides = plan ? [...keys] : [];
				});
			}}
		>
			<strong>{d.name}</strong>
			<label>
				<input
					type="checkbox"
					checked={b.enabled}
					onChange={() =>
						edit((c) => {
							const a = c.links.bindings.find((x) => x.id === b.id);
							if (a) a.enabled = !a.enabled;
						})
					}
				/>
				启用检测
			</label>
			<label>
				列别名
				<input name="alias" defaultValue={b.alias} />
			</label>
			<div className="scopeGrid">
				{timing.map(([k, label, min, max]) => (
					<ScopedInput
						key={k}
						inputName={k}
						field={{
							id: `time:${k}`,
							label,
							type: k === "gate" ? "number" : "integer",
							min,
							max,
						}}
						value={b[k]}
						shared={plan?.[k]}
						linked={!!plan}
						override={keys.has(k)}
						toggle={() => toggle(k)}
					/>
				))}
				{desc?.parameters
					.filter((f) => f !== editor)
					.map((f) => (
						<ScopedInput
							key={JSON.stringify(f)}
							field={f}
							value={b.params[f.id]}
							shared={
								scopeOf(f, desc.calibration) === "local"
									? undefined
									: plan?.params[f.id]
							}
							linked={!!plan}
							override={keys.has(`p:${f.id}`)}
							toggle={() => toggle(`p:${f.id}`)}
							calibration={desc.calibration}
						/>
					))}
			</div>
			{editor && (
				<>
					<input
						type="hidden"
						name={`p:${editor.id}`}
						value={shown ? JSON.stringify(shown) : ""}
					/>
					<small>圆环标定 · 角色独立</small>
					<Circles
						count={Number(
							editor.count_from
								? (b.params[editor.count_from] ??
										desc?.parameters.find((f) => f.id === editor.count_from)
											?.default)
								: 1,
						)}
						frame={frame}
						value={shown}
						auto={layout(debug?.response?.suggestion, frame)}
						onChange={adjust}
					/>
				</>
			)}
			<button type="submit">保存参数</button>
			<button
				type="button"
				disabled={!h?.pid || testing}
				onClick={() =>
					command("test", b.id)
						.then(() => {
							adjust(undefined);
							set(undefined);
							test(true);
						})
						.catch(report)
				}
			>
				{testing ? "测试中…" : "测试已保存参数"}
			</button>
			<button
				type="button"
				onClick={() =>
					edit((c) => {
						c.links.bindings = c.links.bindings.filter((x) => x.id !== b.id);
					})
				}
			>
				解除关联
			</button>
			<small>{s.errors[b.id] || h?.error || s.values[b.id]?.error}</small>
			{debug && (
				<>
					<small className="warning">{debug.error}</small>
					{debug.request && !editor && (
						<img
							alt="送检 ROI"
							src={`data:image/png;base64,${debug.request.image.data}`}
						/>
					)}
					<pre>{JSON.stringify(debug.request?.params, null, 2)}</pre>
					<pre>{JSON.stringify(debug.response, null, 2)}</pre>
					{!debug.error &&
						desc?.metrics.map((f) => (
							<Value
								key={f.id}
								field={f}
								metric={debug.response?.metrics?.find((x) => x.id === f.id)}
							/>
						))}
				</>
			)}
		</form>
	);
}
export function Links({
	m,
	pilot,
	roi,
	s,
}: {
	m: Model;
	pilot: string;
	roi: string;
	s: Status;
}) {
	const ds = m.config.registry.detectors;
	const links = m.config.links.bindings.filter(
		(b) => b.character_id === pilot && b.roi_id === roi,
	);
	return (
		<details>
			<summary style={{ cursor: "pointer", padding: "10px 14px" }}>
				关联检测器 · {links.length}
			</summary>
			{links.map((b) => {
				const d = ds.find((x) => x.id === b.detector_id);
				const plan = m.config.links.plans.find((p) => p.id === b.plan_id);
				return (
					d && (
						<div key={b.id}>
							{plan && (
								<small>
									方案 · {plan.name}
									　取消继承可单独编辑，重新勾选后恢复方案值。点击保存参数生效。
								</small>
							)}
							<Link
								key={JSON.stringify([b.plan_id, b.overrides, plan])}
								plan={plan}
								d={d}
								b={b}
								s={s}
							/>
						</div>
					)
				);
			})}
			<div className="monitorForm">
				<select
					aria-label="添加关联"
					value=""
					onChange={(e) => {
						const detector_id = e.target.value;
						void edit((c) => {
							c.links.bindings.push({
								id: crypto.randomUUID(),
								character_id: pilot,
								roi_id: roi,
								detector_id,
								alias: "",
								interval_ms: 500,
								debounce_count: 3,
								enabled: true,
								params: {},
								gate: 4,
								heartbeat_ms: 10000,
							});
						});
					}}
				>
					<option disabled value="">
						{ds.length ? "＋ 添加关联" : "请先注册检测器"}
					</option>
					{ds.map((d) => (
						<option key={d.id} value={d.id}>
							{d.name}
						</option>
					))}
				</select>
			</div>
		</details>
	);
}
