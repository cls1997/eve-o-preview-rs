import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { View } from "./model";
export default function Overlay() {
	const [view, setView] = useState<View>();
	const [menu, setMenu] = useState(false);
	const [fault, setFault] = useState("");
	type Drag = {
		x: number;
		y: number;
		resize: boolean;
		offsetX: number;
		offsetY: number;
		moving: boolean;
		pending?: Promise<void>;
	};
	const drag = useRef<Drag | null>(null);
	const follow = (a: Drag, op: "follow" | "move") =>
		invoke<void>("overlay_action", { op, dx: a.offsetX, dy: a.offsetY }).catch(
			(e) => setFault(String(e)),
		);
	const drop = (a: Drag) =>
		void Promise.resolve(a.pending).then(() => follow(a, "move"));
	useEffect(() => {
		let alive = true,
			timer = 0,
			prev = "";
		async function loop() {
			try {
				const v = await invoke<View | null>("view");
				const json = JSON.stringify(v);
				if (alive && prev !== json) {
					prev = json;
					setView(v ?? undefined);
				}
			} catch (e) {
				setFault(String(e));
			}
			if (alive) timer = window.setTimeout(loop, 200);
		}
		void loop();
		return () => {
			alive = false;
			clearTimeout(timer);
		};
	}, []);
	useEffect(() => {
		void invoke("overlay_action", {
			op: "menu",
			dx: menu ? 1 : 0,
			dy: 0,
		}).catch((e) => setFault(String(e)));
	}, [menu]);
	if (!view) return null;
	const { highlight } = view.settings;
	const mode = view.layout.locked
		? "lock"
		: view.layout.unlocked
			? "unlock"
			: "inherit_lock";
	const op = (op: string, dx = 0, dy = 0) => {
		setMenu(false);
		void invoke("overlay_action", { op, dx, dy }).catch((e) =>
			setFault(String(e)),
		);
	};
	return (
		<div
			role="application"
			className="overlay"
			style={{
				cursor: view.locked ? "pointer" : "move",
			}}
			onContextMenu={(e) => {
				e.preventDefault();
				setMenu(!menu);
			}}
			onPointerDown={(e) => {
				if (menu || e.button !== 0) return;
				e.currentTarget.setPointerCapture(e.pointerId);
				drag.current = {
					offsetX: Math.round(e.clientX * devicePixelRatio),
					offsetY: Math.round(e.clientY * devicePixelRatio),
					moving: false,
					x: e.screenX,
					y: e.screenY,
					resize: !view.roi && !view.locked && e.clientX > innerWidth - 14,
				};
			}}
			onPointerMove={(e) => {
				const a = drag.current;
				if (!a || a.resize || view.locked || !(e.buttons & 1)) return;
				if (!a.moving && Math.hypot(e.screenX - a.x, e.screenY - a.y) < 4)
					return;
				a.moving = true;
				if (!a.pending)
					a.pending = follow(a, "follow").finally(() => {
						a.pending = undefined;
					});
			}}
			onLostPointerCapture={() => {
				const a = drag.current;
				drag.current = null;
				if (a?.moving) drop(a);
			}}
			onPointerUp={(e) => {
				const a = drag.current;
				if (!a || e.button !== 0) return;
				drag.current = null;
				const dx = e.screenX - a.x,
					dy = e.screenY - a.y;
				if (!a.moving && Math.hypot(dx, dy) < 4)
					void invoke("action", { target: view.client });
				else if (!view.locked) {
					if (a.resize) op("resize", Math.round(dx));
					else drop(a);
				}
			}}
		>
			{!view.locked && !view.roi && <span className="handle">◢</span>}
			{fault && <span className="tag">{fault}</span>}
			<div
				aria-hidden="true"
				className="absolute inset-0 pointer-events-none"
				style={{
					borderStyle: "solid",
					borderWidth:
						Math.round(highlight.width * devicePixelRatio) / devicePixelRatio,
					borderColor:
						view.active && highlight.enabled ? highlight.color : "#202c37",
				}}
			/>
			{menu && (
				<div className="popup">
					{[
						["unlock", "解锁"],
						["lock", "锁定"],
						["inherit_lock", "跟随全局"],
					].map(([action, label]) => (
						<button
							key={action}
							type="button"
							aria-pressed={mode === action}
							onClick={() => op(action)}
						>
							{mode === action && "✓ "}
							{label}
						</button>
					))}
					<button type="button" onClick={() => op("hide")}>
						隐藏
					</button>
					{!view.roi && (
						<>
							<button type="button" onClick={() => op("reset")}>
								恢复尺寸
							</button>
							<button type="button" onClick={() => op("editor")}>
								创建 ROI
							</button>
						</>
					)}
					<button type="button" onClick={() => setMenu(false)}>
						关闭菜单
					</button>
				</div>
			)}
		</div>
	);
}
