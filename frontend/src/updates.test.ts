import { invoke } from "@tauri-apps/api/core";
import { afterEach, expect, it, vi } from "vitest";
import { installVersion } from "./updates";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
afterEach(() => {
	vi.unstubAllGlobals();
	vi.clearAllMocks();
});

it("取消更新时不启动安装", async () => {
	vi.stubGlobal("window", { confirm: () => false });
	expect(await installVersion("0.3.0")).toBe(false);
	expect(invoke).not.toHaveBeenCalled();
});

it("只提交用户确认的版本号", async () => {
	vi.stubGlobal("window", { confirm: () => true });
	expect(await installVersion("0.3.0")).toBe(true);
	expect(invoke).toHaveBeenCalledWith("install_update", { version: "0.3.0" });
});
