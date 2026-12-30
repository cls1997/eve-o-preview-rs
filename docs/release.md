## 首次发布准备

更新源预设为公开仓库 `cls1997/eve-o-preview-rs`。客户端匿名读取 `https://github.com/cls1997/eve-o-preview-rs/releases/latest/download/latest.json`。仓库创建并发布首个带清单的稳定版后，检查更新才能成功。

1. 在 GitHub 创建对应仓库，推送 `main` 并确认 [Windows 工作流](../.github/workflows/ci.yml) 通过。若更换仓库，在首次分发前同步修改 [Tauri 配置](../tauri.conf.json) 的更新地址。
2. 备份与配置中公钥配对的私钥。专用私钥默认保存在 `$HOME/.tauri/eve-o-preview-rs.key`。请将备份加密保管，禁止提交私钥。丢失私钥后，既有客户端无法信任新密钥签发的安装包。
3. 将私钥文件内容写入仓库的 Actions Secret `TAURI_SIGNING_PRIVATE_KEY`。如私钥有密码，再设置 `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`。在已登录 GitHub CLI 的 PowerShell 中可通过管道传入私钥，避免在终端打印。

```powershell
Get-Content -Raw "$HOME/.tauri/eve-o-preview-rs.key" | gh secret set TAURI_SIGNING_PRIVATE_KEY --repo cls1997/eve-o-preview-rs
```

## 发布 Windows x64 稳定版

1. 同步更新 `tauri.conf.json`、`Cargo.toml`、`frontend/package.json` 和 README 的版本，运行 `cargo check` 并提交更新后的 `Cargo.lock`。自动更新只接受比本机更新的版本。
2. 在经检查的主干提交上创建并推送 `vX.Y.Z` 标签。请限制发布标签的创建权限。标签工作流会使用签名密钥。
3. 测试通过后，工作流使用[发布配置](../tauri.release.conf.json)构建并签名 NSIS 安装包，再由[清单脚本](../tools/update-manifest.ps1)生成固定到该标签的下载链接。发布前通过 Tauri 解析清单、核对版本并用内置公钥验签。
4. 工作流核对同次构建的免安装版 `eve-o-preview-rs.exe` 与标签的版本号，并自动将它与安装版 `setup.exe`、安装包签名 `setup.exe.sig` 和更新清单 `latest.json` 一起上传。检查草稿中的四个附件后，将草稿发布为最新稳定版。应用内更新仍使用安装包。要保留免安装方式，请从托盘退出后手动替换 EXE。
5. 用上一个支持更新的版本实测发现新版、取消、确认安装和重启后配置保留。首次支持更新的版本需手动分发。

草稿和预发布版不会作为稳定版分发。更新签名与 Windows Authenticode 代码签名相互独立。
