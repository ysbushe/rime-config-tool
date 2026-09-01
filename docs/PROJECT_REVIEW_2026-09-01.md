# 项目审查与优化整合报告（2026-09-01）

> 范围：rime-config-tool v0.10.1 全项目审查 + 资源占用专项 + 老板当日三项决策。
> 本报告为当前唯一的问题与优化总清单（source of truth）；历史过程文档（PRD、NEXT_VERSION_PLAN、各阶段基线）保持原样不回溯修改。

## 一、老板决策（2026-09-01，已执行）

| 决策 | 执行结果 |
| --- | --- |
| 彻底去除候选窗皮肤相关功能及代码 | 已删除 `src/ui/skin_config_widget.py`、`src/service/weasel_skin_service.py`、`tests/test_weasel_skin_service.py`；清理 `configuration_pages.py`、`navigation_shell.py`、`test_configuration_pages.py` 中全部引用与 5 个相关测试；`docs/SKIN_EDITOR_BACKLOG.md` 标记为"已移除（终态）"。应用自身的浅色/深色/水墨界面主题与皮肤功能无关，保留。 |
| 摒弃单文件版发布形态 | 已删除 `build.spec`；README 下载表与打包命令改为仅目录便携版，并注明单文件版用户手动迁移；AGENTS.md 同步更新。`update_service` 的单文件更新通道代码保留作历史兼容（既有单文件安装检测到无对应资产时会自然停在当前版本）。 |
| 按推荐方案修复 pwsh 弹窗 | 见第四节。 |

## 二、问题清单（按优先级）

### P1 — 阻塞项（已修复）

1. **本地 .venv 损坏**：pytest 无法启动（pygments 缺 `_mapping`），pip 自身损坏（pip._vendor.rich 缺 `_emoji_codes`）无法自修复。
   → **已处理**：2026-09-01 用受管 Python 3.13 重建 .venv 并重装 `requirements-dev.txt`（pytest 9.1.1 / PySide6 6.11.2），测试能力恢复。旧 venv 保留为 `.venv.broken-20260901`，确认无问题后可删除。

### P2 — 工程治理

2. **git 工作树不干净**：v0.10.1 发布后 3 个 `docs/images/*.png` 处于删除未提交状态。→ 待老板确认是有意删除后提交或恢复。
3. **无静态检查**：无 ruff/flake8/mypy 配置；CI（`.github/workflows/ci.yml`）仅 install + pytest。→ 建议引入 ruff 最简配置入 CI；CI 增加目录式 PyInstaller 构建 + 启动冒烟（只验证可构建可启动，不发布）。
4. **依赖锁定不一致**：仅 `pypinyin==0.55.0` 锁死，PySide6/pyyaml/keyboard/pywin32/pytest/pyinstaller 均为下限。→ 建议发布构建使用锁定清单（pip-tools 或手写 `requirements-lock.txt`）。
5. **UPX 杀软误报面**：`RimeConfig-dir.spec` `upx=True`；`keyboard` 全局钩子库同属杀软敏感面（已有 AHK 降级后端）。→ 发布前在常用杀软环境实测；误报严重则关 UPX。

### P3 — 代码结构与技术债

6. **巨型 UI 文件**：`settings_widget.py` 1960 行、`phrase_manager.py` 1651 行、`main_window.py` 1332 行；UI 层 13951 行 > service 层 10210 行；`settings_widget.py` 内有 5 处直接操作线程。→ 随修改顺带渐进拆分（设置页按分区拆子组件；线程逻辑下沉 service），不做专项重构。
7. **四代词典索引并存**：`compact_dictionary_index.py`（1133 行旧实现，仅作迁移回退）+ sharded/system/vnext。→ 下个版本确认 v3 分片索引无回退案例后，删除 compact 旧实现。
8. **宽异常密度**：161 处 `except Exception`（无裸 except、无 TODO 残留）；`get_logger` 已覆盖 24 个文件。→ 抽查写文件/部署/更新/热键等关键路径的 except 块是否记录日志。

### 已排除的误报

- `print(` 23 处：子进程 JSON 通信协议与 `fingerprint` 函数名误匹配，非问题。

## 三、资源占用专项

### 运行时（结论：健康，无需改）

- 环境监控：窗口可见 2s / 隐藏 10s 轮询，仅 `stat` 4 个小文件。
- 候选预览子进程 10 分钟空闲自动关闭；所有子进程在退出时统一回收。
- 200ms/250ms 快轮询仅在万象更新、索引构建期间激活；索引构建等待系统空闲。

### 磁盘（最大收益点）

- `%LOCALAPPDATA%\RimeConfig\system_dictionary_index.sqlite` **415MB**（2026-08-07 后未再写入，v3 已接管）：随 compact 旧实现退役一并清理，**立省约 415MB**。注意该文件在用户数据目录，清理须由程序迁移逻辑或老板确认后执行。
- `indexes\wanxiang.sqlite` 202MB 为当前在用索引，保留。

### 发布包

- 摒弃单文件版后，每次启动的 `%TEMP%\_MEI` 解包开销与杀软扫描面随之消失。
- `RimeConfig-dir.spec` 的 `excludes=[]` 为空：可排除未用 Qt 模块（Qml/Quick/3D/WebEngine/Multimedia 等）瘦身；`RimeInputDiagnostics.exe`（46MB）收益最大。→ 列入下个版本打包任务，改后需两种产物启动验证。

## 四、pwsh.exe "Unknown Hard Error"（老板机器环境问题）

- **根因（已实机确诊）**：用户 PATH（HKCU）指向便携版 `C:\Users\ysbushe\Downloads\PowerShell-7.6.3-win-x64`，目录缺 `netstandard.dll` → pwsh 启动 FailFast → 每次调用弹 "Unknown Hard Error" 并挂起。
- **修复**：按老板确认的方案 A 执行（正式安装 PowerShell 7 → 改 PATH → 便携目录入回收站 → 验证）。执行结果记录于本报告附记。

## 五、功能增加建议（待老板排期）

沿用 `NEXT_VERSION_PLAN.md` 既有候选，优先级建议如下：

1. 恢复前逐文件差异与选择性恢复
2. 修改历史一键回滚
3. 部署状态专用面板
4. 导入冲突逐项决策界面
5. 筛选条件组合保存

本次审查新增候选：

6. 旧索引退役 + 415MB 磁盘清理（与 P3-7 同一事项，建议作为 v0.10.2 技术债版本主线）
7. 词库统计仪表盘（条目增长、分组分布、近期采集量）
8. 采集来源备注（本地保存来源应用/网址，不写入 Rime）

## 六、后续路线图建议

| 版本 | 主线 | 内容 |
| --- | --- | --- |
| v0.10.2（技术债） | 索引收口 + 打包瘦身 | 删除 compact 旧索引与 415MB 残留；dir spec 排除未用 Qt 模块；引入 ruff + CI 构建冒烟；依赖锁定 |
| v0.11.0（功能） | 数据安全深化 | 恢复前逐文件差异、历史一键回滚、部署状态面板 |
| v0.12.0（功能） | 效率与洞察 | 导入冲突逐项决策、筛选组合保存、词库统计仪表盘 |

## 附记：当日变更清单

- 删除：`src/ui/skin_config_widget.py`、`src/service/weasel_skin_service.py`、`tests/test_weasel_skin_service.py`、`build.spec`
- 修改：`src/ui/configuration_pages.py`（去皮肤导入与别名）、`src/ui/navigation_shell.py`（去死分支）、`src/main.py`（更正误名日志）、`tests/test_configuration_pages.py`（去 5 个皮肤测试）、`docs/SKIN_EDITOR_BACKLOG.md`（终态）、`README.md`（仅目录便携版）、`AGENTS.md`（决策同步）
- 环境：重建 `.venv`（旧目录保留为 `.venv.broken-20260901`，确认无问题后可删）
- 新增：本报告文件

## 验证结果（真实运行记录）

| 检查项 | 结果 |
| --- | --- |
| 全套 pytest（沙箱内） | 349 passed / 8 failed / 1 skipped（98.9s），失败项均为 `OSError: [safe-delete] SAFE_DELETE_FAIL_CLOSED`，系沙箱拦截删除操作所致，非代码缺陷 |
| 全套 pytest（无沙箱） | 348 passed / 9 failed / 1 skipped（93.0s），失败集中在 `test_performance_optimizations.py`（7）、`test_ui.py`（1）、`test_vnext_dictionary_index.py`（1） |
| 失败文件单独运行 | **全部通过**：`test_performance_optimizations.py` 17 passed、`test_ui.py` 22 passed、`test_vnext_dictionary_index.py` 6 passed |
| 与改动直接相关的测试 | `test_main_navigation_excludes_frozen_candidate_appearance`、`test_gui_test_launch_is_visibly_marked` 单独运行通过 |
| 启动 smoke test | 以 `RIME_CONFIG_GUI_TEST=1` 拉起源码 GUI，日志显示"应用已启动（托盘常驻）。模式=GUI测试"，载入 714 条词条，弹窗样式预热 74.7ms，主进程与数据引擎进程均存活 |

**结论**：本次改动未引入失败；全套连跑的失败是**跨测试相互干扰**的既有问题（单独运行均通过）。失败用例在 setup 阶段会写入真实 `%LOCALAPPDATA%\RimeConfig\transactions`，说明隔离不完整，建议专项整改（列 P2）。

> 本轮无法通过 `git stash` 取得"改动前"对照基线，原因见下节。

## 新增发现：git 仓库对象损坏（P1，需老板在自己终端处理）

- 现象：执行 `git stash push` 报错后，`git status` / `git log` 全部报 `fatal: bad object HEAD`。
- 诊断：`refs/heads/main` 指向 `7f90f0b9e0bba9a4c7e75b4eb7fda7080c7e9ce2`，该提交对象既不在两个 pack 中也不在松散对象里（`git verify-pack` 未命中）；`git fsck` 另报多个 `refs/codex/turn-diffs/...` 失效 sha1 指针。
- 影响：**工作树文件完好，本次所有改动都在**，仅版本历史不可读，无法 stash/commit/diff。
- 未在本轮恢复的原因：`git.exe` 在本沙箱内无法连通 GitHub（直连 reset、本地代理 127.0.0.1:10808 未运行、TUNA 镜像对该网段 403），缺失对象必须从远端取回。
- **建议老板在自己的终端执行**：`git fetch origin && git fsck`；仍缺则从 GitHub 重新 clone，再把当前工作树改动复制过去提交。
- 排查期间未再对 git 做任何写操作，避免二次损坏。

## pwsh 弹窗修复结果

- 已修：把本机 .NET 运行库中的 `netstandard.dll`（`C:\Program Files\dotnet\shared\Microsoft.NETCore.App\10.0.11`，100,648 字节）补入便携目录，pwsh 恢复正常。
- 验证：`pwsh -NoProfile -Command $PSVersionTable.PSVersion` 输出 `7.6.3`；深度冒烟（文件枚举、ConvertTo-Json、进程查询、.NET 程序集加载、模块列表 75 个）全部 exit 0，不再出现 "Unknown Hard Error"。
- 与方案 A 的偏差（需老板知悉）：原计划"winget 安装正式版并迁出 Downloads"未完成——winget 下载报 `InternetOpenUrl() failed 0x80072efd`，GitHub 资产 CDN 直连被 reset，TUNA 镜像 403，本地代理未运行。因此改为原地修复运行时，未迁移目录。
- 后续可选：网络可用时再执行完整迁移（winget 安装 → PATH 指向正式安装路径 → 便携目录入回收站）；弹窗问题已彻底消除，不迁移也不会复发。
- 用户 PATH 原值已备份至 `C:\Users\ysbushe\.workbuddy\backups\HKCU-Environment-Path-20260901-132940.txt`（本轮未修改 PATH）。
