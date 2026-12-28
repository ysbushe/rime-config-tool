# RIME 配置小工具

> 面向 Windows 10/11 与小狼毫（Weasel）的轻量极速个人词库与配置维护工具。  
> **Rust + 原生 Win32 + 内置 SQLite WAL + Windows WinHTTP**｜单文件仅约 **2.3 MB**｜常驻私有内存约 **5 MB**｜托盘静默 **< 1 MB**

![词库工作台主界面](docs/images/01-library-workspace.png)

## 核心亮点

- **极致轻快低占用**：原生编译、零运行时依赖，冷启动毫秒级；最小化至系统托盘后自动裁剪工作集至 **0.07 MB** 级，单实例唤醒采用 Windows 事件零轮询等待。
- **高效选词采集与多编码调序**：全局热键在当前屏幕**独立弹出采集框**（不唤醒主窗口），内置 **2×2 推荐编码**（全拼、简拼、紧凑、混剪）、附加多编码维护与同编码候选模拟排序。
- **百万词典毫秒检索**：内置单文件 SQLite 索引（WAL 模式），支持按来源词典筛选、全量浏览以及按拼音、简拼首字母或汉字瞬时直查。
- **安全可逆与原生热更新**：关键写入前自动备份并支持一键还原；内置纯 Rust SHA-256 校验与 WinHTTP 流式热更新，应用内一键升级重启。

---

## 最新版本：`v2.1.2`

- **彻底修复全局快捷键修改**：快捷键框升级为原生按键捕获框，聚焦即暂停旧热键并直接捕获组合键（支持 `F1–F12`、`Ctrl/Alt/Shift/Win` 组合及小键盘），按 `Enter` 或点击「确定」即刻核查冲突并落盘生效。
- **采集框独立弹出**：按下全局热键触发采集时，主窗口继续静默留在系统托盘，采集框作为独立置顶浮窗居中显示在当前鼠标所在屏幕并自动聚焦输入框。
- **词库列表默认倒序置顶**：词库工作台默认按录入顺序倒序展示，最近新增词条始终显示在第 1 行最上方；点击表头可随时切换排序。

完整历次变更请查看 [更新记录（docs/RELEASE_NOTES.md）](docs/RELEASE_NOTES.md)。

---

## 为什么需要这个工具

Rime 是一款优秀的本地离线输入法——轻量、可定制、无商业广告，词库与配置完全由用户掌控；但它本身缺少面向日常维护的图形化界面。

RIME 配置小工具将“发现一个常用词”到“它按合适的编码与候选位次出现在输入法中”的过程缩短为一次快捷键采集、确认和保存，并把多编码、权重、词典检索、分组、输入体检、备份恢复与部署收口到同一个极轻量的桌面窗口中。

## 核心功能与界面一览

### 1. 采集与多编码调序

在任意程序中选中字词后按下全局快捷键，即可在当前屏幕独立弹出采集框，不打断当前窗口；保存后自动更新个人词库并触发小狼毫重新部署，配合**托盘气泡 + 右下角轻量浮层**双保险提示。

![采集与多编码调序](docs/images/02-quick-capture-dialog.png)

### 2. 词典中心

内置单文件 SQLite 索引（WAL 模式），支持按来源词典筛选、全量浏览以及按拼音、简拼首字母或汉字毫秒级检索，并可一键加入或置顶到个人词库。

![词典中心](docs/images/03-dict-center.png)

### 3. 词库维护与备份恢复

集中提供输入环境体检（首字落英文、偶发双退格诱因检测与一键安全修复）、外部词库导入导出、重复词条清理、旧版缓存清理，以及写前自动备份与历史版本一键还原。

![词库维护与备份恢复](docs/images/04-maintenance.png)

### 4. 设置、全局快捷键与主题

- 快捷键框支持聚焦即捕获组合键，点击「确定」或按 `Enter` 立即核查全局占用、生效并落盘。
- 支持小狼毫 `0.18.0+` 部署器自动识别、开机静默自启、单实例保护及原生 GitHub 单文件一键热更新。
- 提供浅色（Light）、深色（Dark）与墨韵（Ink）三套主题实时切换。

![设置页](docs/images/05-settings.png)

| 深色主题（Dark） | 墨韵主题（Ink） |
| --- | --- |
| ![深色主题](docs/images/06a-theme-dark.png) | ![墨韵主题](docs/images/06b-theme-ink.png) |

---

## 下载与运行

前往 [GitHub Releases](https://github.com/ysbushe/rime-config-tool/releases/latest) 下载：

| 文件 | 适用方式 |
| --- | --- |
| `RimeConfig.exe` | 原生单文件绿色版（约 **2.3 MB**，推荐）。直接运行即可，支持应用内一键校验并热更新重启。 |
| `RimeConfig-portable.zip` | 历史 Python 目录便携版（`v0.10.x`）。 |

> 自 `v2.0.0` 起全面切换为原生单文件 `RimeConfig.exe`；仍在使用旧版目录便携版（`v0.10.x`）的用户请下载新版 `RimeConfig.exe` 手动迁移一次，之后可直接使用应用内原生热更新。

## 基本使用流程

1. 首次启动会自动探测 Rime 用户目录与 `WeaselDeployer.exe`（未识别时可在「设置」手动选择）。
2. 在「词库工作台」维护已有词条、分组与权重（默认最新新增置顶，支持 `Ctrl+K` 全局命令面板直达）。
3. 在工作或阅读时选中文字，按下全局快捷键在独立采集框中确认编码、权重和分组后保存。
4. 保存后自动或手动点击「重新部署」生效，可在右下角气泡与浮层确认状态。

## 受管文件

程序主要维护以下 Rime 文本文件（兼容 UTF-8 无 BOM 格式）：

- `custom_phrase.txt`：个人自定义短语、编码与权重（Tab 分隔：`文本\t编码\t权重`）。
- `custom_phrase.txt.groups.json`：词条分组 sidecar 元数据。
- `*.custom.yaml`：输入习惯补丁（如 `page_size`、`enable_user_dict`、`switches/@0/reset: 0`、`inline_preedit`）。
- `symbols_v.yaml`：自定义符号表。
- 只读读取 `user.yaml`、`default.yaml` / `default.custom.yaml` 及 `*.dict.yaml` 用于方案识别与 SQLite 词典索引。

## 开发与构建

### 原生版（Rust + Win32，`native/`）

```powershell
cargo test --manifest-path native/Cargo.toml
cargo build --release --manifest-path native/Cargo.toml
```

### 历史 Python 版（`src/`）

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements-dev.txt
.\.venv\Scripts\python.exe -m pytest -q
.\.venv\Scripts\python.exe -m src.main
```

### 按需输入诊断

输入诊断已直接内置于原生主程序中，默认不常驻运行或监控按键；仅在「设置 → 打开输入诊断窗」时打开，关闭后随即停止。诊断日志位于 `%LOCALAPPDATA%\RimeConfig\diagnostics\input-events.jsonl`，仅记录进程名、窗口类与修饰键状态，不读取窗口标题、实际按键、剪贴板或组词内容。

## 相关链接

- [用户说明](docs/USER_GUIDE.md)
- [完整更新记录](docs/RELEASE_NOTES.md)
- [GitHub Releases](https://github.com/ysbushe/rime-config-tool/releases/latest)

## 许可证

除另有说明外，本仓库中由项目作者原创的代码和文档采用 [MIT License](LICENSE) 许可。第三方依赖、组件和引用资源继续适用其各自的许可证。
