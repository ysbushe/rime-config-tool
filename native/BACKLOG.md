# RIME 配置小工具 v2.1.0（原生版）后续待办清单

- 登记日期：2026-12-13
- 更新日期：2026-12-17
- 当前分支：`v2-native`
- 当前状态：已完成全部待办并升级至 `v2.1.0`，待用户本地验收与决定是否提交 Git

---

## [x] 1. 制作并嵌入应用与系统托盘专属图标（已完成 · v2.1.0）

- **处理结果**：
  - 生成多分辨率专属图标 `native/assets/app.ico`（含 16 / 24 / 32 / 48 / 64 / 128 / 256 px，同步更新 `assets/app.ico`）。
  - 新增 `native/app.rc` 并在 `native/build.rs` 通过 Windows SDK `rc.exe` 嵌入图标资源与 `VERSIONINFO`（`2.1.0.0`）。
  - 在 `native/src/win32/mod.rs` 新增 `load_app_icon()`，于主窗口 `WNDCLASSEXW`、`WM_SETICON` 及右下角系统托盘 `NOTIFYICONDATAW.hIcon` 统一加载，并监听 `TaskbarCreated` 防止 Explorer 重启后托盘图标丢失。

## [x] 2. 采集/修改词条及重新部署完成增加气泡提示（已完成 · v2.1.0）

- **处理结果**：
  - 在 `native/src/main.rs` 注册 `SetCurrentProcessExplicitAppUserModelID("RimeConfigTool.Desktop")`。
  - 新增 `native/src/win32/toast.rs`，实现 **Windows 原生托盘气泡（`Shell_NotifyIconW(NIM_MODIFY)` + `NIF_INFO`）+ 右下角轻量不抢焦点浮动提示（`SW_SHOWNOACTIVATE`）双保险**。
  - 在词条采集/修改保存完成、输入习惯/符号保存、小狼毫重新部署完成（成功/失败）及热更新重启完成后自动弹出提示。

## [x] 3. 补齐并实测原生 GitHub 热更新（已完成 · v2.1.0）

- **处理结果**：
  - 在 `native/src/core/update.rs` 内置纯 Rust FIPS 180-4 SHA-256 校验、HTTP 状态码校验、动态 `User-Agent`、WinHTTP 流式下载 `RimeConfig.exe`、PE 文件头与 SHA-256 摘要校验、Windows 原位重命名（`.exe.old`）热替换、失败自动回滚及启动清理机制。
  - 经过单元测试与隔离本地 HTTP 模拟服务器全链路 E2E 验证（含篡改拦截与成功重启清理）。
