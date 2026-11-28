# RimeConfig 0.10.2 本地构建与验证

老板于 2026-10-10 明确授权版本更新和打包。当前源码 0.10.1 递增为 0.10.2，沿用 Python/PySide6/Qt Widgets 和目录式便携版；不发布、不推送、不合并，不操作真实 Rime、自启或万象。

## 执行计划

1. 保护现有工作树和旧 dist；只增补本版说明与版本号。
2. 安装并记录新环境的构建依赖，运行完整隔离测试。
3. 使用 RimeConfig-dir.spec 在新的暂存目录 clean 构建。
4. 以真实冻结 EXE 验证 host 管道、索引查询、GUI/诊断和中文空格路径，修复实际构建缺陷。
5. 核验资源和安全隔离后生成新的本地目录便携包/ZIP，记录摘要，拉起带 GUI测试中 的隔离源码。

旧 RELEASE_NOTES.md 的 v0.11.0 是 2026-09-01 决策记录，并非当前源码版本；当前 __version__ 和上一轮现场均为 0.10.1。本轮递增为 0.10.2，沿用其皮肤移除和目录式发布决定，不恢复单文件版。

## 实际完成

- `src/__init__.py` 正式版本更新为 0.10.2；README 原有内容与本轮开始前快照逐字节相同（仅前插本版说明），老板已有 LICENSE 全文保持相同。没有整理、提交或覆盖工作树。
- 运行时沿用 `.venv-upgrade`：Python 3.13.16、PySide6-Essentials/shiboken6 6.11.2、pypinyin 0.55.0。构建安装 PyInstaller 6.22.3、hooks-contrib 2026.7，完整环境记录在 `requirements-build-lock.txt`；`pip check` 无损坏依赖。
- 完整隔离回归：**397 passed, 1 skipped，83.85 s**。日志/XML 为 `Temp/release-0.10.2/desktop-tests.log`、`desktop-tests.xml`，退出码 0。跳过项是原有本地完整词典快照的 opt-in 检查。
- 第一次完整测试与打包并行时 2 failed / 395 passed / 1 skipped；随后执行环境中的独立重跑为 10 failed / 387 passed / 1 skipped / 323.68 s，集中在后台子进程超时。最小复现中普通启动、CREATE_NO_WINDOW 均正常，BELOW_NORMAL_PRIORITY_CLASS 启动连简单 print 子进程也无法按时返回。同一源码与原启动参数在独立桌面回归中全部通过，没有降低阈值或修改后台优先级代码。失败记录保留，执行环境故障不计入通过结果。

## 冻结构建修正与验收

初始 clean 构建成功，但真正启动冻结 GUI 时 QtCore 报 DLL 程序入口缺失。Analysis TOC 显示从 Codex 开发依赖的 Poppler PATH 误收集 `icuuc.dll`，其导出缺少 Qt 所需的 20 个 UCNV 接口；同时误收集 libheif 的系统兼容 DLL。源运行时使用 Windows 的 ICU，故源码通过不能替代该冻结检查。

最小修正位于 `RimeConfig-dir.spec`：只在两份 Analysis 期间将 PATH 限定为本解释器、Python 基础目录与 Windows/System32，随后恢复原 PATH。重新 clean 构建的 TOC 不再引用 Codex native/Poppler/libheif；随包 DLL/PYD 的相互导入检查没有缺失导出。没有修改 Qt、Python 或生产业务功能。

最终构建命令：

```powershell
.\.venv-upgrade\Scripts\python.exe -m PyInstaller --noconfirm --clean --distpath Temp/release-0.10.2/final-dist --workpath Temp/release-0.10.2/final-build RimeConfig-dir.spec
```

真实构建退出码 0，PyInstaller 日志时间 67.497 s；记录 `Temp/release-0.10.2/final-build.log`。该数值只描述本次构建，不作为性能改进比较。

实际运行过的冻结检查：

- EXE 在 `Temp/release-0.10.2/最终 验证/RimeConfig` 中文与空格安装路径、不同工作目录下通过 data host hello/ping、错误版本/未知操作、shutdown。stdout 每行均为合法 JSON，无非协议污染；退出码 0、stderr 空。
- 在合成 Rime 上新建 1400 行分片索引，单次耗时 **522.12 ms**；全码 `xiangxing`、简码 `xx`、混合简码 `wti`、`nü` 和 `hái` 的首次/后续结果与源码读取同一索引的候选、编码、排序等完整字段一致。原始请求、结果和耗时为 `frozen-final-verification.json`，不能把此单次数据称作冷启动或冻结版前后性能对比。
- preview host 使用测试目录缺失 DLL 返回明确错误、正常 shutdown；未加载真实 librime。
- 实际桌面主窗口显示 `v0.10.2 · GUI测试中`，词库表加载 13 条合成记录，QSS/图标可见；“新增词条”对话框正常打开。默认冻结备份实际写入隔离 `Documents/RIME 配置小工具/Backups`。
- 最终主 EXE 与诊断 EXE 分别在 offscreen 模式启动、存活 5 s 后由验证脚本停止；诊断没有启动错误。记录 `offscreen-frozen-smoke.json`。这是非交互 smoke，不能算诊断窗口交互通过。
- Qt qwindows/SVG 插件、拼音拆分器、音节表、汉字拼音依赖及应用资源已核验。构建警告为条件平台/可选模块，并已结合真实启动和协议结果检查。

桌面自动验证采用 computer-use；用户按物理 Escape 中止后即停止该技能的全部操作。**没有完成冻结新增保存、生成全拼按钮、输入习惯/符号保存、诊断窗口交互和三主题的人工验收**。不把此前源码回归当作这些冻结交互已通过。

## 本地交付

- 目录：`dist/releases/0.10.2/RimeConfig`，249 个文件，共 107,874,720 bytes（含使用说明、项目与运行时包许可证/元数据）。主程序和诊断程序均须保留 `_internal`。
- ZIP：`dist/releases/0.10.2/RimeConfig-portable.zip`，44,101,021 bytes。
- SHA-256：`b51c38d08a9a8dcdaa16a71cbd8dea0165c666ecf3a29c1fbafc3ab3b8d01de0`。`SHA256.json` 保存 ZIP 及每个目录文件的摘要；ZIP CRC 和必需目录/EXE/plugin 路径已检查。
- 包内没有测试数据、设置、虚拟环境、测试启动器或测试环境变量配置；正式版本常量只有 0.10.2，GUI 标识通过测试环境临时启用。
- 原 dist、旧 ZIP、旧 `.venv`、旧索引均保留，没有发布、推送、合并或签名。

源码 GUI 已准备：`scripts/start_isolated_gui.ps1` 启动 `.venv-upgrade` 的源码，使用 `Temp/release-0.10.2/source-gui` 合成数据，并由 `isolated_gui.py` 安装网络、注册表、部署、自启和写入边界保护，标题带“GUI测试中”。由于用户中止电脑操作，本轮未在中止后继续拉起可见源码窗口；可运行该启动脚本继续人工测试。临时 C# 桌面启动器仅用于把隔离子进程带到实际桌面，不进入应用或交付包，不是生产框架迁移。

## 未验证与边界

本地构建产物已生成，冻结交互验收仍有上述未完成项；不称为已通过全部 Release 验收。没有真实小狼毫部署/输入法生效、真实自启修改、万象更新或真实用户写入测试；没有干净 Windows 10/11 机器、杀毒误报/签名验证。本轮不宣称冻结资源收益；源码同口径三次量测及其限制仍见 `UPGRADE_2026_10_10.md`。
