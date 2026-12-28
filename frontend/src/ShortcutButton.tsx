import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { Keyboard, X } from "lucide-react";
import { report } from "./model";
import { shortcut, readable, shortcutLabel } from "./shortcut";

export function ShortcutButton({
	name,
	value,
	change,
}: {
	name: string;
	value: string;
	change: (value: string) => void;
}) {
	const [hint, setHint] = useState("");
	const stop = useRef<(() => void) | null>(null);
	useEffect(() => () => stop.current?.(), []);
	function start() {
		if (stop.current) {
			stop.current();
			return;
		}
		const token = crypto.randomUUID();
		const channel = new Channel<string>();
		setHint("准备中…");
		const ready = invoke("record_shortcut", { channel, token });
		function cancel() {
			if (stop.current !== cancel) return;
			stop.current = null;
			window.removeEventListener("keydown", down, true);
			window.removeEventListener("blur", cancel);
			setHint("");
			void ready
				.then(
					() => invoke("stop_recording", { token }),
					() => {},
				)
				.catch(report);
		}
		function finish(key: string) {
			if (stop.current !== cancel) return;
			cancel();
			if (key !== "Escape") change(key);
		}
		function down(e: KeyboardEvent) {
			e.preventDefault();
			e.stopPropagation();
			if (e.repeat) return;
			const result = shortcut(e.code, e);
			if (result.value) finish(result.value);
			else setHint(result.hint ?? "请按快捷键");
		}
		stop.current = cancel;
		channel.onmessage = (raw) => finish(readable(raw));
		window.addEventListener("keydown", down, true);
		window.addEventListener("blur", cancel);
		void ready
			.then(() => {
				if (stop.current === cancel) setHint("请按快捷键 · Esc 取消");
			})
			.catch((e) => {
				cancel();
				report(e);
			});
	}
	const label = hint || shortcutLabel(value) || "点击录入";
	return (
		<span className="inline-flex items-center gap-1">
			<button
				type="button"
				aria-label={`${name} · ${label}`}
				aria-pressed={!!hint}
				className={hint ? "primary" : ""}
				onClick={start}
				onBlur={() => stop.current?.()}
			>
				<Keyboard size={15} />
				{label}
			</button>
			{value && !hint && (
				<button
					type="button"
					title="清除快捷键"
					aria-label={`清除${name}`}
					onClick={() => change("")}
				>
					<X size={14} />
				</button>
			)}
		</span>
	);
}
