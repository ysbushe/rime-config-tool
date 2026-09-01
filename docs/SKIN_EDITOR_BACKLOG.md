# 候选窗皮肤功能记录 —— 已移除（终态）

- 状态：**已移除（老板最终决策）**
- 冻结日期：2026-08-10
- 移除日期：2026-09-01
- 决策：老板明确"彻底去除皮肤相关功能及代码"，不再解冻、不再恢复。

## 移除范围

- 已删除 `src/ui/skin_config_widget.py`（候选窗外观编辑页，约 1081 行）。
- 已删除 `src/service/weasel_skin_service.py`（Weasel 皮肤读写服务，约 530 行）。
- 已删除 `tests/test_weasel_skin_service.py`（对应测试）。
- 已清理 `src/ui/configuration_pages.py` 中的 `SkinConfigWidget` 导入与 `CandidateAppearanceWidget` 别名。
- 已清理 `src/ui/navigation_shell.py` 中为已剔除页面保留的"外观"图标死分支。
- 已清理 `tests/test_configuration_pages.py` 中 5 个候选窗外观测试，保留输入习惯测试。
- 已更正 `src/main.py` 中误名为"启动期皮肤预热"的日志（实为快速收藏弹窗样式预热）。
- 上述文件均为 git 跟踪文件，如需查阅历史实现可从 git 历史恢复；本项目不再恢复该功能。

## 不受影响的部分

- 应用自身的浅色/深色/水墨三套界面主题（QSS 主题体系）与候选窗皮肤无关，继续保留。
- 用户 Rime 目录中已有的 `weasel.custom.yaml` 等个人配置不由本工具删除，保持原样。

## 历史问题（随功能移除一并关闭）

以下冻结期间记录的已知问题随代码移除而关闭，不再处理：

- 页面多次切换后的重复卡顿（YAML 重复解析与控件连锁刷新）。
- 设置页信息密度偏低。
- 鼠标滚轮误改下拉框/数字框取值。
- Qt 模拟预览与小狼毫实际渲染不一致。
