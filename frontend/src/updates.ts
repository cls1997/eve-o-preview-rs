import { invoke } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";

export async function installVersion(version: string) {
	if (!window.confirm(`安装 ${version} 将关闭预览工具，请先保存设置。继续吗？`))
		return false;
	await invoke("install_update", { version });
	return true;
}

export function useUpdates() {
	const [version, setVersion] = useState<string | null>(null);
	const [status, setStatus] = useState("");
	const [busy, setBusy] = useState(false);
	const check = useCallback(async () => {
		setBusy(true);
		setStatus("正在检查更新…");
		setVersion(null);
		try {
			const next = await invoke<string | null>("check_update");
			setVersion(next);
			setStatus(next ? "发现新版本" : "已是最新版本");
		} catch {
			setStatus("无法检查更新，请稍后重试");
		} finally {
			setBusy(false);
		}
	}, []);

	useEffect(() => {
		if (import.meta.env.PROD) void check();
	}, [check]);

	async function install() {
		if (!version || busy) return;
		setBusy(true);
		setStatus("正在下载并验证更新…");
		try {
			if (!(await installVersion(version))) setStatus("已取消安装");
		} catch {
			setStatus("更新失败，请重新检查更新");
		} finally {
			setBusy(false);
		}
	}
	return { version, status, busy, check, install };
}
