import { planAccountMerge, type Addition } from "./accountMerge";
import { readable } from "./shortcut";
import { ShortcutButton } from "./ShortcutButton";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import {
	Monitor,
	Scan,
	Keyboard,
	SlidersHorizontal,
	Pause,
	Play,
	Eye,
	EyeOff,
	Lock,
	Unlock,
	ChevronRight,
	Layers,
	Users,
	Settings2,
	Command,
	ArrowUp,
	ArrowDown,
	Plus,
	Focus,
	X,
	Orbit,
} from "lucide-react";
import {
	action,
	edit,
	refresh,
	report,
	editShortcut,
	useApp,
	type Client,
	type Model,
	type Group,
	snapshot,
	restore,
} from "./model";
import { Plans } from "./Plans";
import { Activity, Workflow } from "lucide-react";
import Editor from "./Editor";
import { Button } from "./components/ui/button";
import { Registry } from "./Registry";
import { DashboardSettings } from "./Dashboard";
const nav = [
	{ name: "客户端", icon: Monitor },
	{ name: "ROI 设置", icon: Scan },
	{ name: "角色切换快捷键", icon: Keyboard },
	{ name: "悬浮窗设置", icon: SlidersHorizontal },
	{ name: "轮换组", icon: Users },
	{ name: "布局方案", icon: Layers },
	{ name: "全局操作快捷键", icon: Command },
	{ name: "应用设置", icon: Settings2 },
	{ name: "检测器管理", icon: Orbit },
	{ name: "状态监控", icon: Activity },
	{ name: "检测方案", icon: Workflow },
];
function Row({ c, m }: { c: Client; m: Model }) {
	const p = m.config.roster.characters.find((p) => p.id === c.id);
	const [binding, setBinding] = useState(false);
	const active = c.id === m.active;
	const cap = m.captures[c.source.id];
	return (
		<article className={active ? "client active" : "client"}>
			<div className="line">
				<div className="avatar">
					<Monitor size={19} />
				</div>
				<div className="grow min-w-0">
					<strong>{c.name}</strong>
					<small>
						{c.source.width} × {c.source.height}　
						{c.conflict
							? "绑定冲突"
							: c.source.minimized
								? "已最小化"
								: active
									? "当前窗口"
									: "已连接"}
					</small>
				</div>
				<button type="button" onClick={() => setBinding(!binding)}>
					绑定
				</button>
				<button
					type="button"
					className="primary"
					disabled={c.conflict}
					onClick={() => action(c.id)}
				>
					切换 <ChevronRight size={14} />
				</button>
			</div>
			{binding && (
				<form
					className="line"
					onSubmit={(e) => {
						e.preventDefault();
						void invoke("bind", {
							source: c.source.id,
							name: new FormData(e.currentTarget).get("name"),
						}).catch(report);
						setBinding(false);
					}}
				>
					<input
						aria-label="角色名"
						name="name"
						placeholder="留空恢复自动识别"
					/>
					<button type="submit">应用</button>
				</form>
			)}
			<div className="line lower">
				<span className="mono">{cap || "DWM"}</span>
				{p && (
					<>
						<label className="grow">
							<input
								type="checkbox"
								checked={p.preview_enabled}
								onChange={() =>
									edit((config) => {
										const a = config.roster.characters.find(
											(x) => x.id === p.id,
										);
										if (a) a.preview_enabled = !a.preview_enabled;
									})
								}
							/>
							全局预览
						</label>
						<button
							type="button"
							onClick={() => useApp.setState({ page: 1, pilot: p.id })}
						>
							<Plus size={14} /> ROI · {p.rois.length}
						</button>
					</>
				)}
			</div>
		</article>
	);
}
function Clients({ m }: { m: Model }) {
	return (
		<>
			<div className="line sub">
				<span className="dot" />
				<b>{m.clients.length} 个在线窗口</b>
				<div className="grow" />
				<button type="button" onClick={() => useApp.setState({ page: 4 })}>
					管理轮换组
				</button>
			</div>
			{m.clients.length ? (
				<section className="cards">
					{m.clients.map((c) => (
						<Row key={c.source.id} c={c} m={m} />
					))}
				</section>
			) : (
				<div className="empty">
					<Orbit size={48} />
					<h2>等待 EVE 客户端</h2>
					<p>启动 EVE Online 并进入角色，预览浮窗会自动出现。</p>
					<small>每秒检测一次 · exefile.exe</small>
				</div>
			)}
		</>
	);
}
function Hotkeys({ m, global }: { m: Model; global: boolean }) {
	const k = m.config.hotkeys;
	const [conflict, setConflict] = useState<{
		target: string;
		choices: Map<string, string>;
		choose: (key: string) => void;
	}>();
	function merge(
		target: string,
		addition: Addition,
		key?: string,
		previous?: string,
	) {
		void editShortcut((c) => {
			setConflict(undefined);
			const state = JSON.stringify(c.hotkeys);
			if (previous && previous !== state)
				throw new Error("快捷键配置已变化，请重新合并");
			const plan = planAccountMerge(c.hotkeys, target, addition);
			if (plan.choices.size > 1 && !key) {
				setConflict({
					target,
					choices: plan.choices,
					choose: (value) => merge(target, addition, value, state),
				});
				return false;
			}
			plan.apply(key);
		});
	}
	const accounts = (fn: (list: typeof k.accounts) => void) =>
		editShortcut((c) => fn(c.hotkeys.accounts));
	const field = (type: "characters" | "global", id: string, name: string) => (
		<div key={id} className="line setting">
			<span className="grow">{name}</span>
			<ShortcutButton
				name={name}
				value={k[type][id] || ""}
				change={(v) =>
					void editShortcut((c) => {
						c.hotkeys[type][id] = v;
					})
				}
			/>
		</div>
	);
	return (
		<>
			<p>点击按键按钮，再按下快捷键。Esc 取消，× 清除。自动检测冲突并保存。</p>
			<div className="panel">
				{global ? (
					<>
						{field("global", "toggle", "显示或隐藏浮窗")}
						{field("global", "lock", "锁定或解锁全部")}
						{field("global", "pause", "暂停或恢复捕获")}
					</>
				) : m.config.roster.characters.length ? (
					m.config.roster.characters.map((c) =>
						field("characters", c.id, c.name),
					)
				) : (
					"登录角色后可设置直达键，无需加入轮换组。"
				)}
			</div>
			{!global && (
				<>
					<h2>账号共用快捷键</h2>
					<p>
						同一账号的角色勾选到一组。按键直达唯一在线的角色，不参与轮换。加入时将角色直达键转为共用键，移出时不恢复。合并后移除来源组。
					</p>
					{k.accounts.map((a) => (
						<section className="panel mb-4" key={a.id}>
							<div className="line setting flex-wrap">
								<input
									aria-label="账号组名称"
									placeholder="账号组名称"
									key={a.name}
									defaultValue={a.name}
									onKeyDown={(e) => {
										if (e.key === "Escape") e.currentTarget.value = a.name;
										if (
											!e.nativeEvent.isComposing &&
											(e.key === "Enter" || e.key === "Escape")
										)
											e.currentTarget.blur();
									}}
									onBlur={(e) => {
										const name = e.currentTarget.value.trim();
										e.currentTarget.value = a.name;
										if (name === a.name) return;
										if (!name || k.accounts.some((x) => x.name === name))
											return report("请输入不重复的账号组名称");
										void accounts((list) => {
											const target = list.find((x) => x.id === a.id);
											if (target) target.name = name;
										});
									}}
								/>
								<ShortcutButton
									name={`${a.name} 共用快捷键`}
									value={a.shortcut}
									change={(v) =>
										accounts((list) => {
											const target = list.find((x) => x.id === a.id);
											if (target) target.shortcut = v;
										})
									}
								/>
								<button
									type="button"
									onClick={() =>
										accounts((list) => {
											const index = list.findIndex((x) => x.id === a.id);
											if (index >= 0) list.splice(index, 1);
										})
									}
								>
									移除组
								</button>
							</div>
							<div className="line setting flex-wrap">
								{m.config.roster.characters.map((p) => (
									<label key={p.id}>
										<input
											type="checkbox"
											checked={a.members.includes(p.id)}
											disabled={k.accounts.some(
												(b) => b.id !== a.id && b.members.includes(p.id),
											)}
											onChange={(e) => {
												const checked = e.currentTarget.checked;
												if (checked) return merge(a.id, { character: p.id });
												void accounts((list) => {
													const target = list.find((x) => x.id === a.id);
													if (target)
														target.members = target.members.filter(
															(id) => id !== p.id,
														);
												});
											}}
										/>
										{p.name}
									</label>
								))}
							</div>
							{k.accounts.length > 1 && (
								<select
									aria-label={`合并到${a.name}`}
									value=""
									onChange={(e) =>
										merge(a.id, { group: e.currentTarget.value })
									}
								>
									<option value="" disabled>
										选择要并入此组的账号组
									</option>
									{k.accounts
										.filter((b) => b.id !== a.id)
										.map((b) => (
											<option key={b.id} value={b.id}>
												{b.name}（{b.members.length} 人）
											</option>
										))}
								</select>
							)}
							{conflict?.target === a.id && (
								<div role="alert">
									<p>快捷键冲突，请选择要保留的按键。其余相关按键将被清除。</p>
									<div className="line flex-wrap">
										{Array.from(conflict.choices, ([key, owner]) => (
											<button
												type="button"
												key={key}
												onClick={() => {
													setConflict(undefined);
													conflict.choose(key);
												}}
											>
												保留 {readable(key)}（
												{m.config.roster.characters.find((p) => p.id === owner)
													?.name ?? owner}
												）
											</button>
										))}
										<button
											type="button"
											onClick={() => setConflict(undefined)}
										>
											取消
										</button>
									</div>
								</div>
							)}
						</section>
					))}
					<button
						type="button"
						onClick={() =>
							accounts((list) => {
								let i = list.length + 1;
								while (list.some((a) => a.name === `账号 ${i}`)) i++;
								list.push({
									id: crypto.randomUUID(),
									name: `账号 ${i}`,
									shortcut: "",
									members: [],
								});
							})
						}
					>
						＋ 添加账号组
					</button>
				</>
			)}
		</>
	);
}
function Settings({ m, app }: { m: Model; app: boolean }) {
	const [s, set] = useState(structuredClone(m.config.settings));
	const dir = m.directory;
	const [saved, mark] = useState(false);

	const change = (fn: () => void) => {
		fn();
		set(structuredClone(s));
		mark(false);
	};
	const p = s.preview,
		g = s.layout,
		h = s.highlight;
	const toggle = (name: string, on: boolean, fn: () => void) => (
		<label className="line setting">
			<span className="grow">{name}</span>
			<input type="checkbox" checked={on} onChange={() => change(fn)} />
		</label>
	);
	const num = (
		name: string,
		n: number,
		min: number,
		max: number,
		fn: (v: number) => void,
	) => (
		<label className="line setting">
			<span className="grow">{name}</span>
			<input
				type="number"
				value={n}
				min={min}
				max={max}
				onChange={(e) => change(() => fn(Number(e.target.value)))}
			/>
		</label>
	);
	return (
		<form
			onSubmit={async (e) => {
				e.preventDefault();
				mark(
					await edit((c) => {
						if (app) c.settings.application = s.application;
						else
							c.settings = {
								...s,
								application: c.settings.application,
								roi: c.settings.roi,
								layout: { ...s.layout, locked: c.settings.layout.locked },
							};
					}),
				);
			}}
		>
			<div className="panel">
				{!app ? (
					<>
						{" "}
						<div className="line setting">
							<span className="grow">预览与 ROI 浮窗</span>DWM · 系统控制刷新
						</div>
						<small>WGC 由框选快照与监控任务按需共享。限帧不影响浮窗。</small>
						{num("WGC 采样上限 · 5–15 FPS", p.fps, 5, 15, (v) => {
							p.fps = v;
						})}
						{num("初始预览宽度", p.width, 80, 4096, (v) => {
							p.width = v;
						})}
						{toggle("浮窗置顶", p.always_on_top, () => {
							p.always_on_top = !p.always_on_top;
						})}
						{toggle("显示角色名称", p.show_character_name, () => {
							p.show_character_name = !p.show_character_name;
						})}
						{toggle("离开游戏时自动隐藏", p.hide_when_inactive, () => {
							p.hide_when_inactive = !p.hide_when_inactive;
						})}
						{num("隐藏延迟 · ms", p.hide_delay_ms, 0, 10000, (v) => {
							p.hide_delay_ms = v;
						})}
						{toggle("高亮当前角色", h.enabled, () => {
							h.enabled = !h.enabled;
						})}
						<label className="line setting">
							<span className="grow">边框颜色</span>
							<input
								type="color"
								value={h.color}
								onChange={(e) =>
									change(() => {
										h.color = e.target.value;
									})
								}
							/>
						</label>
						{num("边框宽度", h.width, 0, 16, (v) => {
							h.width = v;
						})}
						{toggle("网格吸附", g.grid_enabled, () => {
							g.grid_enabled = !g.grid_enabled;
						})}
						{num("正方形网格边长 · 逻辑像素", g.grid_size, 1, 256, (v) => {
							g.grid_size = v;
						})}
						{toggle("浮窗边缘吸附", g.edge_enabled, () => {
							g.edge_enabled = !g.edge_enabled;
						})}
						{num("吸附距离 · 逻辑像素", g.edge_distance, 1, 128, (v) => {
							g.edge_distance = v;
						})}
						<label className="line setting">
							<span className="grow">锁定全部浮窗</span>
							<input
								type="checkbox"
								checked={m.config.settings.layout.locked}
								onChange={() => action("lock")}
							/>
						</label>
					</>
				) : (
					toggle("关闭面板后保留托盘", s.application.close_to_tray, () => {
						s.application.close_to_tray = !s.application.close_to_tray;
					})
				)}
			</div>
			<div className="line mt-5">
				<button type="submit" className="primary">
					{saved ? "已保存" : "保存设置"}
				</button>
				{!app && (
					<button
						type="button"
						onClick={() => {
							if (window.confirm("恢复所有浮窗的默认位置与尺寸？"))
								void edit((c) => {
									c.layouts.overlays = [];
								});
						}}
					>
						重置布局
					</button>
				)}
			</div>
			{app && (
				<>
					<h2>诊断信息</h2>
					<small>
						{dir} · {Object.keys(m.captures).length} 个捕获任务
					</small>
				</>
			)}
		</form>
	);
}
export default function App() {
	const { model: m, page, message } = useApp();
	useEffect(() => {
		const read = () => refresh().catch(report);
		void read();
		const id = setInterval(read, 700);
		const listener = listen<string>("edit-roi", (e) =>
			useApp.setState({
				page: 1,
				pilot: e.payload,
				createRoi: crypto.randomUUID(),
			}),
		);
		return () => {
			clearInterval(id);
			void listener.then((stop) => stop());
		};
	}, []);
	if (!m) return <main>{message || "正在连接本机服务…"}</main>;
	return (
		<div className="shell">
			<aside>
				<div className="brand">
					<Focus size={24} /> EVE-O <span>RS</span>
				</div>
				{[
					{ title: "工作区", pages: [0, 9] },
					{ title: "区域与检测", pages: [1, 10, 8] },
					{ title: "浮窗与布局", pages: [3, 5] },
					{ title: "快捷键", pages: [2, 4, 6] },
				].map((group) => (
					<section key={group.title}>
						<div className="caption">{group.title}</div>
						{group.pages.map((i) => {
							const { name, icon: Icon } = nav[i];
							return (
								<button
									type="button"
									aria-current={page === i ? "page" : undefined}
									className={page === i ? "selected" : ""}
									key={name}
									onClick={() => useApp.setState({ page: i })}
								>
									<Icon size={16} />
									{name}
									{i === 0 && <span className="count">{m.clients.length}</span>}
								</button>
							);
						})}
					</section>
				))}
				<div className="grow" />
				<button
					type="button"
					className={page === 7 ? "selected" : ""}
					onClick={() => useApp.setState({ page: 7 })}
				>
					<Settings2 size={16} />
					应用设置<span className="count">0.2.0</span>
				</button>
			</aside>
			<main key={page}>
				<header className="line">
					<h1 className="grow">{nav[page].name}</h1>
					<Button onClick={() => action("lock")}>
						{m.config.settings.layout.locked ? (
							<>
								<Unlock />
								解锁全部
							</>
						) : (
							<>
								<Lock />
								锁定全部
							</>
						)}
					</Button>
					<Button onClick={() => action("toggle")}>
						{m.hidden ? (
							<>
								<Eye />
								显示浮窗
							</>
						) : (
							<>
								<EyeOff />
								隐藏浮窗
							</>
						)}
					</Button>
					<Button onClick={() => action("pause")}>
						{m.paused ? (
							<>
								<Play />
								恢复捕获
							</>
						) : (
							<>
								<Pause />
								暂停捕获
							</>
						)}
					</Button>
				</header>
				{(message || m.error) && (
					<div className="line error">
						<span className="grow">{message || m.error}</span>
						<button
							aria-label="关闭"
							type="button"
							onClick={() => {
								report("");
								void invoke("dismiss");
							}}
						>
							<X size={14} />
						</button>
					</div>
				)}
				{page === 8 ? (
					<Registry m={m} />
				) : page === 9 ? (
					<DashboardSettings m={m} />
				) : page === 0 ? (
					<Clients m={m} />
				) : page === 1 ? (
					<Editor m={m} />
				) : page === 10 ? (
					<Plans m={m} />
				) : page === 2 || page === 6 ? (
					<Hotkeys key={page} m={m} global={page === 6} />
				) : page === 4 ? (
					<Groups m={m} />
				) : page === 5 ? (
					<Profiles m={m} />
				) : (
					<Settings key={page} m={m} app={page === 7} />
				)}
			</main>
		</div>
	);
}

function Groups({ m }: { m: Model }) {
	const groups = m.config.rotation.groups;
	const [name, setName] = useState("");
	return (
		<>
			<p>
				新角色不会自动入组。每组只轮换已加入的在线角色，同一角色可以加入多个组。
			</p>
			<form
				className="line my-5"
				onSubmit={async (e) => {
					e.preventDefault();
					if (!name.trim() || groups.some((g) => g.name === name.trim()))
						return report("请输入不重复的组名");
					if (
						await edit((c) => {
							c.rotation.groups.push({
								name: name.trim(),
								id: crypto.randomUUID(),
								members: [],
								previous: "",
								next: "",
							});
						})
					)
						setName("");
				}}
			>
				<input
					aria-label="组名"
					placeholder="新组名称"
					value={name}
					onChange={(e) => setName(e.target.value)}
				/>
				<button type="submit" className="primary">
					新建轮换组
				</button>
			</form>
			{groups.map((g) => (
				<GroupCard key={g.id} g={g} m={m} />
			))}
		</>
	);
}
function GroupCard({ g, m }: { g: Group; m: Model }) {
	const [drag, setDrag] = useState("");
	const update = (fn: (group: Group) => void) =>
		editShortcut((c) => {
			const group = c.rotation.groups.find((x) => x.id === g.id);
			if (group) fn(group);
		});
	const move = (id: string, to: number) =>
		update((group) => {
			if (!group.members.includes(id)) return;
			group.members = group.members.filter((x) => x !== id);
			group.members.splice(to, 0, id);
		});
	const pilots = m.config.roster.characters;
	const online = (id: string) =>
		m.clients.some((c) => c.id === id && !c.conflict && !c.temporary);
	const count = g.members.filter(online).length;
	return (
		<section className="panel mb-5">
			<div className="line setting">
				<strong className="grow">
					{g.name}　
					<small>
						{count} / {g.members.length} 在线
					</small>
				</strong>
				<button
					type="button"
					disabled={!count}
					onClick={() => action(`previous:${g.id}`)}
				>
					上一位
				</button>
				<button
					type="button"
					disabled={!count}
					onClick={() => action(`next:${g.id}`)}
				>
					下一位
				</button>
				<button
					type="button"
					onClick={() => {
						if (window.confirm(`删除轮换组「${g.name}」及其按键？`))
							void edit((c) => {
								c.rotation.groups = c.rotation.groups.filter(
									(x) => x.id !== g.id,
								);
							});
					}}
				>
					删除组
				</button>
			</div>
			<div className="line setting flex-wrap">
				<span>上一位</span>
				<ShortcutButton
					name={`${g.name} 上一位`}
					value={g.previous}
					change={(v) =>
						void update((x) => {
							x.previous = v;
						})
					}
				/>
				<span>下一位</span>
				<ShortcutButton
					name={`${g.name} 下一位`}
					value={g.next}
					change={(v) =>
						void update((x) => {
							x.next = v;
						})
					}
				/>
			</div>
			{g.members.map((id, i) => (
				// biome-ignore lint/a11y/noStaticElementInteractions: 同时提供上下移动按钮
				<div
					key={id}
					className="line setting"
					draggable
					onDragStart={() => setDrag(id)}
					onDragEnd={() => setDrag("")}
					onDragOver={(e) => e.preventDefault()}
					onDrop={() => {
						if (drag) void move(drag, i);
						setDrag("");
					}}
				>
					<span className="mono">{i + 1}</span>
					<span className="grow">{pilots.find((x) => x.id === id)?.name}</span>
					<small>{online(id) ? "在线" : "不可用 · 跳过"}</small>
					<button
						type="button"
						aria-label="上移"
						disabled={!i}
						onClick={() => move(id, i - 1)}
					>
						<ArrowUp size={15} />
					</button>
					<button
						type="button"
						aria-label="下移"
						disabled={i === g.members.length - 1}
						onClick={() => move(id, i + 1)}
					>
						<ArrowDown size={15} />
					</button>
					<button
						type="button"
						onClick={() =>
							update((x) => {
								x.members = x.members.filter((k) => k !== id);
							})
						}
					>
						移出
					</button>
				</div>
			))}
			<label className="line setting">
				添加成员
				<select
					value=""
					onChange={(e) => {
						const id = e.target.value;
						if (id)
							void update((x) => {
								x.members.push(id);
							});
					}}
				>
					<option value="">选择角色…</option>
					{pilots
						.filter((x) => !g.members.includes(x.id))
						.map((x) => (
							<option key={x.id} value={x.id}>
								{x.name}
							</option>
						))}
				</select>
				{!g.members.length && <small>空组不会切窗</small>}
			</label>
		</section>
	);
}
function Profiles({ m }: { m: Model }) {
	const [name, setName] = useState("");
	const { current, profiles } = m.config.profiles;
	const save = (title: string) =>
		edit((c) => {
			const p = snapshot(c, title, m.positions);
			c.profiles.profiles = c.profiles.profiles.filter((x) => x.name !== title);
			c.profiles.profiles.push(p);
			restore(c, p);
		});
	return (
		<>
			<p>
				保存各角色预览和 ROI
				的位置、尺寸或倍率、显隐及锁定。拖动浮窗后，点击更新才会覆盖方案。
			</p>
			<form
				className="line my-5"
				onSubmit={async (e) => {
					e.preventDefault();
					const title = name.trim();
					if (!title || profiles.some((x) => x.name === title))
						return report("请输入不重复的方案名");
					if (await save(title)) setName("");
				}}
			>
				<input
					aria-label="方案名"
					placeholder="新方案名称"
					value={name}
					onChange={(e) => setName(e.target.value)}
				/>
				<button type="submit" className="primary">
					保存当前布局为新方案
				</button>
			</form>
			{profiles.length > 0 && (
				<section className="panel">
					{profiles.map((p) => (
						<div key={p.name} className="line setting">
							<strong className="grow">
								{p.name}{" "}
								{current === p.name && <span className="selected">· 当前</span>}
							</strong>
							<small>{p.entries.length} 个浮窗</small>
							<button type="button" onClick={() => edit((c) => restore(c, p))}>
								加载
							</button>
							<button
								type="button"
								onClick={() => {
									if (window.confirm(`用当前布局覆盖「${p.name}」？`))
										void save(p.name);
								}}
							>
								更新
							</button>
							<button
								type="button"
								onClick={() => {
									if (window.confirm(`删除方案「${p.name}」？当前浮窗将保留。`))
										void edit((c) => {
											c.profiles.profiles = c.profiles.profiles.filter(
												(x) => x.name !== p.name,
											);
											if (c.profiles.current === p.name)
												c.profiles.current = "";
										});
								}}
							>
								删除
							</button>
						</div>
					))}
				</section>
			)}
		</>
	);
}
