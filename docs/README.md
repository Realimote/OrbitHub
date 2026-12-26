# Orbit Hub 文档

[中文上手指南](../README.zh.md) · [English overview](../README.md) · [锁定决策](../DECISIONS.md) · [术语表](GLOSSARY.md)

## 验收当前版本

在 [Phase 4A 验收记录](PHASE-4A.md)核对候选程序的 SHA256，并按同一构建记录结果。下列清单按测试内容划分，阶段编号表示最初引入该功能的版本。

| 检查内容 | 操作与判据 |
| --- | --- |
| 热键、焦点、配置热重载、会话恢复 | [Phase 2 回传与补验](PHASE-2-SMOKE.md) |
| 主副环、编辑器、启动、UAC、壁纸取色和液态玻璃 | [Phase 3C 星环与设置](PHASE-3C-SMOKE.md) |
| 托盘、游戏模式、输入法、搜索、文件服务、图标和安装 | [Phase 3D 搜索与交付](PHASE-3D-SMOKE.md) |
| 完整回归、性能测量与故障报告 | [测试矩阵](TESTING.md) |
| 安装包、便携版、校验、升级与卸载 | [发布清单](RELEASE.md) |

## 设计与开发

- [交互设计](UX.md)说明星环、搜索、设置、键盘操作与减少动态效果。
- [数据模型](DATA-MODEL.md)说明配置位置、字段校验、迁移与恢复。[搜索与启动](SEARCH.md)说明索引、排序、文件来源和可用动作。
- [运行时架构](ARCHITECTURE.md)说明单进程中的模块、线程和接口。[安全设计](SECURITY.md)说明权限、信任边界和已知限制。
- [开发手册](DEVELOPMENT.md)包含环境准备、构建、验证与 CI 流程。[路线图](ROADMAP.md)区分当前交付范围与后续计划。

## 图标与图表

| 内容 | 预览 | 源文件与交付物 |
| --- | --- | --- |
| 启动器 | [主环示意图](assets/orbit-hub-ring.svg) | [浅色图标](assets/orbit-hub-light.svg) · [深色图标](assets/orbit-hub-dark.svg) · [透明图形](assets/orbit-hub.svg) · [等待动画](assets/orbit-hub-dynamic.svg) · [Windows ICO](assets/orbit-hub.ico) |
| 运行时架构 | [PNG](assets/orbit-hub-runtime.png) | [交互图](diagrams/orbit-hub-runtime.html) · [JSON](diagrams/orbit-hub-runtime.architecture.json) |
| 星环与搜索状态机 | [PNG](assets/orbit-hub-state.png) | [交互图](diagrams/orbit-hub-state.html) · [JSON](diagrams/orbit-hub-state.lifecycle.json) |

修改图表时编辑 JSON，按 [Archify 说明](diagrams/README.md)重新生成 HTML。

## 历史记录

[Phase 0 设计审查结案表](DEVELOPMENT-ISSUES.md)保留 32 项决策去向。[Phase 1 探针交接](PHASE-1-CLOSEOUT.md)和 [Phase 3A、3B 原型记录](PHASE-3C-SMOKE.md#原型记录)仅供追溯，当前版本需独立验收。
