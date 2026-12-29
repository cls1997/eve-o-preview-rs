import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState, type PointerEvent } from "react";
import {
	type Model,
	type Character,
	type Roi,
	type Rect,
	normalized,
	pixels,
	edit,
	packet,
	report,
	scales,
	useApp,
} from "./model";

import { Links } from "./Registry";
import { useMonitor, type Binding } from "./monitor";

function revealTab(tab: HTMLButtonElement | null) {
	tab?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

export default function Editor({ m }: { m: Model }) {
	const pilot = useApp((s) => s.pilot);
	const chars = m.config.roster.characters;
	const selected = chars.find((c) => c.id === pilot) ?? chars[0];
	if (!selected)
		return <div className="empty">登录或手动绑定角色后可创建 ROI。</div>;
	return (
		<>
			<nav className="pilotStrip" aria-label="选择角色">
				{chars.map((c) => (
					<button
						key={c.id}
						type="button"
						ref={selected.id === c.id ? revealTab : undefined}
						aria-pressed={selected.id === c.id}
						onClick={() => useApp.setState({ pilot: c.id })}
					>
						<span
							className={
								m.clients.some((x) => x.id === c.id && !x.conflict)
									? "presence online"
									: "presence"
							}
						/>
						{c.name}
						<span className="count">{c.rois.length}</span>
					</button>
				))}
			</nav>
			<Workspace key={selected.id} m={m} c={selected} />
		</>
	);
}
const uid = () => crypto.randomUUID();
function Workspace({ m, c }: { m: Model; c: Character }) {
	const source = m.clients.find((x) => x.id === c.id && !x.conflict)?.source.id;
	const [image, setImage] = useState<ImageData>(),
		[busy, setBusy] = useState(false);
	const [rect, setRect] = useState<Rect>(),
		[zoom, setZoom] = useState(1),
		[name, setName] = useState(""),
		[id, setId] = useState("");
	const status = useMonitor(m.mac === undefined);
	const [region, setRegion] = useState("");
	const current = c.rois.find((r) => r.id === region) ?? c.rois[0];
	const request = useApp((s) => s.createRoi);
	const createButton = useRef<HTMLButtonElement>(null);
	useEffect(() => {
		if (
			request &&
			useApp.getState().createRoi === request &&
			!busy &&
			useApp.getState().pilot === c.id
		) {
			useApp.setState({ createRoi: undefined });
			createButton.current?.click();
		}
	}, [request, busy, c.id]);
	function cloneLink(b: Binding) {
		const copy = structuredClone(b);
		const desc = status.health[b.detector_id]?.description;
		if (desc?.calibration) delete copy.params[desc.calibration];
		for (const f of desc?.parameters ?? [])
			if (f.editor === "circles") delete copy.params[f.id];
		return copy;
	}
	const dialog = useRef<HTMLDialogElement>(null);
	const error = useApp((s) => s.message);
	const [copyFrom, copy] = useState("");
	const [targets, setTargets] = useState<string[]>([]);
	const canvas = useRef<HTMLCanvasElement>(null),
		crop = useRef<HTMLCanvasElement>(null);
	const drag = useRef<{
		x: number;
		y: number;
		mode: string;
		rect?: Rect;
		left: number;
		top: number;
	} | null>(null);
	const width = image?.width || 1,
		height = image?.height || 1;
	const px = rect ? pixels(rect, width, height) : undefined;
	function choose(r?: Roi, template = false) {
		dialog.current?.showModal();
		setImage(undefined);
		setZoom(1);
		if (source && !m.paused) void snap();
		copy(template ? r?.id || "" : "");
		setId(template ? "" : r?.id || "");
		setName(r?.name || "");
		setRect(r?.rect);
	}
	async function snap() {
		if (!source) return;
		setBusy(true);
		try {
			const f = packet(
				await invoke<ArrayBuffer>("frame", { source, pilot: c.id }),
			);
			if (f) setImage(f.image);
			else report("快照为空，请刷新");
		} catch (e) {
			report(e);
		} finally {
			setBusy(false);
		}
	}
	useEffect(() => {
		if (image) canvas.current?.getContext("2d")?.putImageData(image, 0, 0);
	}, [image]);
	useEffect(() => {
		if (rect && image && canvas.current && crop.current) {
			const p = pixels(rect, image.width, image.height);
			crop.current.width = p.w;
			crop.current.height = p.h;
			crop.current
				.getContext("2d")
				?.drawImage(canvas.current, p.x, p.y, p.w, p.h, 0, 0, p.w, p.h);
		}
	}, [rect, image]);
	function move(e: PointerEvent<HTMLDivElement>) {
		const a = drag.current,
			box = canvas.current?.getBoundingClientRect();
		if (!a || !box) return;
		const dx = e.clientX - a.x,
			dy = e.clientY - a.y;
		if (a.mode === "pan") {
			e.currentTarget.scrollTo(a.left - dx, a.top - dy);
			return;
		}
		if (a.rect && a.mode !== "new") {
			const p = pixels(a.rect, width, height),
				u = (dx * width) / box.width,
				v = (dy * height) / box.height;
			if (a.mode === "size")
				setRect(normalized(p.x, p.y, p.w + u, p.h + v, width, height));
			else
				setRect(
					normalized(
						Math.min(width - p.w, p.x + u),
						Math.min(height - p.h, p.y + v),
						p.w,
						p.h,
						width,
						height,
					),
				);
		} else if (Math.abs(dx) > 1 && Math.abs(dy) > 1) {
			setRect(
				normalized(
					((Math.min(e.clientX, a.x) - box.left) * width) / box.width,
					((Math.min(e.clientY, a.y) - box.top) * height) / box.height,
					(Math.abs(dx) * width) / box.width,
					(Math.abs(dy) * height) / box.height,
					width,
					height,
				),
			);
		}
	}
	async function save(template: boolean) {
		if (!rect || !name.trim()) return;
		const next = {
			name: name.trim(),
			rect,
			id: template ? uid() : id || uid(),
			enabled: true,
			scale: m.config.settings.roi.default_scale,
		};
		if (
			await edit((conf) => {
				if (template) {
					conf.templates.templates.push(next);
					return;
				}
				const list = conf.roster.characters.find((p) => p.id === c.id)?.rois;
				const existing = list?.find((r) => r.id === id);
				if (existing) {
					existing.rect = rect;
					existing.name = next.name;
				} else {
					list?.push(next);
					if (copyFrom)
						for (const b of conf.links.bindings.filter(
							(b) => b.character_id === c.id && b.roi_id === copyFrom,
						))
							conf.links.bindings.push({
								...cloneLink(b),
								id: uid(),
								roi_id: next.id,
							});
				}
			})
		) {
			if (!template) {
				setRegion(next.id);
				dialog.current?.close();
			}
		}
	}
	return (
		<>
			<div className="line tools regionTools">
				<strong className="grow">{c.name}</strong>
				<label>
					新建默认倍率
					<select
						value={m.config.settings.roi.default_scale}
						onChange={(e) => {
							const scale = Number(e.target.value);
							void edit((conf) => {
								conf.settings.roi.default_scale = scale;
							});
						}}
					>
						{scales.map((x) => (
							<option key={x} value={x}>
								{x}×
							</option>
						))}
					</select>
				</label>
				<button
					type="button"
					className="primary"
					disabled={busy}
					ref={createButton}
					onClick={() => choose()}
				>
					＋ 新建 ROI
				</button>
			</div>
			<dialog className="roiDialog" ref={dialog} aria-label="ROI 框选">
				<div className="line tools">
					<strong className="grow">
						{id ? "编辑" : "新建"} ROI · {c.name}
					</strong>
					<button type="button" onClick={() => dialog.current?.close()}>
						关闭
					</button>
				</div>
				{error && <p className="warning">{error}</p>}
				<div className="line tools">
					<button
						type="button"
						className="primary"
						disabled={!source || busy || m.paused}
						onClick={snap}
					>
						{busy ? "抓取中…" : image ? "刷新快照" : "获取快照"}
					</button>

					<label>
						缩放
						<input
							type="range"
							min="1"
							max="5"
							step=".25"
							value={zoom}
							onChange={(e) => setZoom(Number(e.target.value))}
						/>
						{zoom}×
					</label>
				</div>
				{image ? (
					<div
						className="stage"
						role="application"
						// biome-ignore lint/a11y/noNoninteractiveTabindex: 编辑器需要接收方向键。
						tabIndex={0}
						aria-label="框选区域"
						onWheel={(e) => {
							if (e.ctrlKey)
								setZoom((z) =>
									Math.max(1, Math.min(5, z - Math.sign(e.deltaY) * 0.25)),
								);
						}}
						onPointerDown={(e) => {
							e.preventDefault();
							const el = e.currentTarget;
							el.focus();
							el.setPointerCapture(e.pointerId);
							drag.current = {
								x: e.clientX,
								y: e.clientY,
								mode:
									e.shiftKey || e.button === 1
										? "pan"
										: (e.target as HTMLElement).dataset.mode || "new",
								rect,
								left: el.scrollLeft,
								top: el.scrollTop,
							};
						}}
						onPointerMove={move}
						onPointerUp={() => {
							drag.current = null;
						}}
						onPointerCancel={() => {
							drag.current = null;
						}}
						onKeyDown={(e) => {
							if (!px || !e.key.startsWith("Arrow")) return;
							e.preventDefault();
							const x =
								px.x +
								Number(e.key === "ArrowRight") -
								Number(e.key === "ArrowLeft");
							const y =
								px.y +
								Number(e.key === "ArrowDown") -
								Number(e.key === "ArrowUp");
							setRect(
								normalized(
									Math.min(width - px.w, x),
									Math.min(height - px.h, y),
									px.w,
									px.h,
									width,
									height,
								),
							);
						}}
					>
						<div style={{ width: `${zoom * 100}%`, position: "relative" }}>
							<canvas width={width} height={height} ref={canvas} />
							{rect && (
								<div
									className="selection"
									data-mode="move"
									style={{
										left: `${rect.x * 100}%`,
										top: `${rect.y * 100}%`,
										width: `${rect.w * 100}%`,
										height: `${rect.h * 100}%`,
									}}
								>
									<i data-mode="size" />
								</div>
							)}
						</div>
					</div>
				) : (
					<div className="empty compact">
						{source
							? "获取原始快照后，拖拽框选感兴趣的区域。"
							: "角色离线或绑定冲突，仍可管理已保存的 ROI。"}
					</div>
				)}
				<small>
					拖动选区移动 · 右下角调整大小 · 方向键微调 · Shift + 拖动平移
				</small>
				{rect && (
					<div className="panel inset">
						<div className="line">
							<input
								aria-label="ROI 名称"
								value={name}
								placeholder="选区名称"
								onChange={(e) => setName(e.target.value)}
							/>
							<button
								type="button"
								className="primary"
								disabled={!name.trim()}
								onClick={() => save(false)}
							>
								{id ? "更新选区" : "创建浮窗"}
							</button>
							<button
								type="button"
								disabled={!name.trim()}
								onClick={() => save(true)}
							>
								另存为模板
							</button>
						</div>
						<small className="mono">
							{image && px ? `${px.w} × ${px.h} px　` : ""}
							{Object.entries(rect)
								.map(([k, v]) => `${k} ${v.toFixed(5)}`)
								.join("　")}
						</small>
						{image && <canvas className="crop" ref={crop} />}
					</div>
				)}
			</dialog>
			{!current ? (
				<div className="empty compact">
					此角色还没有 ROI，可新建区域或从下方模板应用。
				</div>
			) : (
				<div className="tabs">
					{c.rois.map((r) => (
						<button
							type="button"
							key={r.id}
							ref={current.id === r.id ? revealTab : undefined}
							aria-pressed={current.id === r.id}
							onClick={() => setRegion(r.id)}
						>
							{r.name}
						</button>
					))}
				</div>
			)}
			<div className="panel">
				{c.rois.map((r) => (
					<div key={r.id} hidden={current?.id !== r.id} className="region">
						<div className="line setting">
							<label className="grow">
								<input
									type="checkbox"
									checked={r.enabled}
									onChange={() =>
										edit((conf) => {
											const a = conf.roster.characters
												.find((p) => p.id === c.id)
												?.rois.find((a) => a.id === r.id);
											if (a) a.enabled = !a.enabled;
										})
									}
								/>
								显示浮窗
							</label>
							<select
								aria-label="缩放倍率"
								value={r.scale}
								onChange={(e) =>
									edit((conf) => {
										const a = conf.roster.characters
											.find((p) => p.id === c.id)
											?.rois.find((a) => a.id === r.id);
										if (a) a.scale = Number(e.target.value);
									})
								}
							>
								{scales.map((x) => (
									<option value={x} key={x}>
										{x}×
									</option>
								))}
							</select>
							<button type="button" onClick={() => choose(r)}>
								重新框选
							</button>
							<button
								type="button"
								onClick={() => {
									choose(r, true);
									if (
										m.mac !== undefined ||
										!confirm("同时复制检测器关联？取消则仅复制区域。")
									)
										copy("");
								}}
							>
								复制
							</button>
							{m.config.roster.characters.length > 1 && (
								<div className="line transfer">
									<select
										aria-label="复制到其他角色"
										value=""
										onChange={(e) => {
											const target = e.target.value;
											const withLinks =
												m.mac === undefined &&
												confirm(
													"同时复制到目标角色的检测器关联？取消则仅复制区域。",
												);
											void edit((conf) => {
												const p = conf.roster.characters.find(
													(x) => x.id === target,
												);
												if (!p) return;
												const id = uid();
												p.rois.push({ ...structuredClone(r), id });
												if (withLinks)
													for (const b of conf.links.bindings.filter(
														(b) => b.character_id === c.id && b.roi_id === r.id,
													))
														conf.links.bindings.push({
															...cloneLink(b),
															id: uid(),
															character_id: target,
															roi_id: id,
														});
											});
										}}
									>
										<option disabled value="">
											复制到其他角色…
										</option>
										{m.config.roster.characters
											.filter((x) => x.id !== c.id)
											.map((x) => (
												<option key={x.id} value={x.id}>
													{x.name}
												</option>
											))}
									</select>
								</div>
							)}
							<button
								type="button"
								onClick={() => {
									if (
										window.confirm(
											m.mac !== undefined
												? "删除此 ROI？"
												: "删除此 ROI 及其所有检测器关联？",
										)
									) {
										void edit((conf) => {
											const p = conf.roster.characters.find(
												(a) => a.id === c.id,
											);
											conf.links.bindings = conf.links.bindings.filter(
												(b) => b.character_id !== c.id || b.roi_id !== r.id,
											);
											if (p) p.rois = p.rois.filter((a) => a.id !== r.id);
											conf.layouts.overlays = conf.layouts.overlays.filter(
												(a) => a.character_id !== c.id || a.roi_id !== r.id,
											);
										});
									}
								}}
							>
								删除
							</button>
						</div>
						{m.mac === undefined && (
							<Links m={m} pilot={c.id} roi={r.id} s={status} />
						)}
					</div>
				))}
			</div>
			<details className="templates panel">
				<summary>
					区域模板 · {m.config.templates.templates.length}{" "}
					<small>仅复制坐标和浮窗设置</small>
				</summary>
				<div className="line tools">
					应用到
					{m.config.roster.characters.map((p) => (
						<label key={p.id}>
							<input
								type="checkbox"
								checked={targets.includes(p.id)}
								onChange={(e) =>
									setTargets(
										e.target.checked
											? [...targets, p.id]
											: targets.filter((x) => x !== p.id),
									)
								}
							/>
							{p.name}
						</label>
					))}
				</div>
				<div className="panel">
					{m.config.templates.templates.map((t) => (
						<div className="line setting" key={t.id}>
							<b className="grow">{t.name}</b>
							<button type="button" onClick={() => choose(t, true)}>
								载入
							</button>
							<button
								type="button"
								disabled={!targets.length}
								onClick={() =>
									edit((conf) => {
										for (const p of conf.roster.characters)
											if (targets.includes(p.id))
												p.rois.push({ ...structuredClone(t), id: uid() });
									})
								}
							>
								应用到 {targets.length} 个角色
							</button>
							<button
								type="button"
								onClick={() =>
									edit((conf) => {
										conf.templates.templates = conf.templates.templates.filter(
											(a) => a.id !== t.id,
										);
									})
								}
							>
								删除
							</button>
						</div>
					))}
				</div>
			</details>
		</>
	);
}
