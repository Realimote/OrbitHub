# Orbit Hub 文档索引

这里是 Orbit Hub 的设计、开发和运维文档。

> 文档目前以中文为主；公开前补英文。英文项目概览见 [`../README.md`](../README.md)。

## 先读什么

1. [`../DECISIONS.md`](../DECISIONS.md) — v1（≡ v0.1.0）锁定决策，唯一契约。
2. [`ARCHITECTURE.md`](ARCHITECTURE.md) — 运行时架构、模块、进程内接口、信任边界。
3. [`UX.md`](UX.md) — 六胶囊、星环/列表、搜索、设置、动效。
4. [`DEVELOPMENT.md`](DEVELOPMENT.md) — 开发流程、阶段、AI 工作流、完成定义。
5. [`DATA-MODEL.md`](DATA-MODEL.md) / [`SEARCH.md`](SEARCH.md) — 配置与搜索细则。

[推送到 GitHub 与 CI 触发条件](DEVELOPMENT.md#推送到-github)

## 全部文档

| 文档 | 内容 |
|---|---|
| [Phase 1b 验收与交接](PHASE-1-CLOSEOUT.md) | 三项结论、延期理由、失败处理和复测时间 |
| [Phase 2 首版手测](PHASE-2-SMOKE.md) | 便携包、启动、托盘、接管、配置和单实例 |
| [Phase 3A 星环原型](PHASE-3A-SMOKE.md) | 两轮录屏反馈及原型操作 |
| [Phase 3B 设置编辑器](PHASE-3B-SMOKE.md) | 星环、输入、四类条目、快捷键和偏好保存 |
| [Phase 3C 启动与外观](PHASE-3C-SMOKE.md) | 条目启动、终端、UAC、设置卫星、编辑器与液态玻璃 |
| [`ARCHITECTURE.md`](ARCHITECTURE.md) | 单进程 Rust + GPUI、双窗口、钩子线程、模块、进程内接口、失效模式、性能预算 |
| [`DEVELOPMENT.md`](DEVELOPMENT.md) | 阶段计划、日常工作流、分支/提交、AI 协作、验证、完成定义 |
| [`DEVELOPMENT-ISSUES.md`](DEVELOPMENT-ISSUES.md) | Phase 0 设计审查问题清单（2026-10-26 全部结案，含去向） |
| [`UX.md`](UX.md) | 六胶囊、Ring（List v0.2）、搜索浮层、设置 IA、热键、动效、可访问性 |
| [`DATA-MODEL.md`](DATA-MODEL.md) | `config.json` schema、Item 类型、图标引用、校验、迁移、便携模式 |
| [`SEARCH.md`](SEARCH.md) | 应用索引、Everything/Listary/Explorer、排序、动作、诊断 |
| [`ROADMAP.md`](ROADMAP.md) | Phase 0 → spike → v0.1 → v0.2 → Android |
| [`TESTING.md`](TESTING.md) | 测试金字塔、Windows 手测矩阵、CI 门禁、性能检查 |
| [`RELEASE.md`](RELEASE.md) | 版本、安装包、签名、更新、发布清单 |
| [`SECURITY.md`](SECURITY.md) | 威胁模型、钩子安全、提权、配置执行、已知限制 |
| [`GLOSSARY.md`](GLOSSARY.md) | 中英术语表 |
| [`diagrams/`](diagrams/) | 两张图的 Archify JSON 源文件与重生成说明 |
| [`assets/`](assets/) | 应用图标（[SVG](assets/orbit-hub.svg) · [Windows ICO](assets/orbit-hub.ico)）、架构图和状态机预览 |

## 两张交互图

- [`diagrams/orbit-hub-runtime.html`](diagrams/orbit-hub-runtime.html) — Windows 运行时架构。
- [`diagrams/orbit-hub-state.html`](diagrams/orbit-hub-state.html) — 星环 / 搜索状态机。

图源与生成的 HTML 都在 [`diagrams/`](diagrams/)，不要手改 HTML；改 JSON 语义后重跑 Archify（需本机有真实浏览器）。

## 文档维护规则

- 2026-10-26 设计审查的 32 条（DI-01..27 + N1..N5）已全部结案，结论并入 [`../DECISIONS.md`](../DECISIONS.md)；逐条去向见 [`DEVELOPMENT-ISSUES.md`](DEVELOPMENT-ISSUES.md)。
- 行为、配置、进程内接口、UI 变化必须同步更新对应文档。
- 决策变化先改 [`../DECISIONS.md`](../DECISIONS.md)，再改文档/图。
- 不删除旧决策；标记 superseded，保留历史。
- 新文档先加到本索引。
