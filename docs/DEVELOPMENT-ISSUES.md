# Phase 0 设计审查结案表

2026-10-26 共结案 32 项，DI-28 至 DI-32 对应追加的 N1 至 N5。下表保留当时的结论和原章节编号。后续架构与预算修订见 [决策清单](../DECISIONS.md)，实测证据见 [Phase 1 交接](PHASE-1-CLOSEOUT.md)。

| ID | 优先级 | 状态 | 处理结论（去向） |
|---|---|---|---|
| DI-01 | P0 | closed | 窗口内透明区吞掉并关闭；窗口外穿透。T-004 / U-010 / ARCH §3.1 |
| DI-02 | P0 | closed | 焦点失败重试一次→不显示 + toast；窗口 spike 退出项 100/100。A-005 / T-004 |
| DI-03 | P0 | closed | 60s 自愈重装 + 解锁/显示/唤醒重装 + 托盘状态。T-003 / ARCH §4.1 |
| DI-04 | P0 | closed | `WM_QUERYENDSESSION`/`WM_ENDSESSION` + clean-exit；lock 记 sessionId/bootTime。T-003 / D-004 |
| DI-05 | P0 | closed | v1 只走 Everything IPC，不做 HTTP；引导 Service + 非提权。S-003 / S-004 / SECURITY §5 |
| DI-06 | P0 | closed | 注册失败 inline + toast + 候选；首次启动冲突检测；托盘兜底。T-001 |
| DI-07 | P0 | closed | 引入 pending-spike + 结案门槛 + baseline commit。新增 Q-009 |
| DI-08 | P1 | closed | v1 ≡ v0.1.0；GLOSSARY 定义；PR 闸门显式。P-002 / Q-007 / GLOSSARY |
| DI-09 | P1 | closed | 删 `search.provider`。DATA-MODEL §3 / S-002 |
| DI-10 | P1 | closed | “pin/导入”改为“设置页导入”。DATA-MODEL §5.4 / SEARCH §3.4 |
| DI-11 | P1 | closed | 配置 `origin`；结果 `kind` + `source` + `provider`。DATA-MODEL §5.4 / ARCH §5.3 / SEARCH §3.4 |
| DI-12 | P1 | closed | 图标统一对象形式。DATA-MODEL §2/§4/§6 |
| DI-13 | P1 | closed | 保存警告、启动确认、离线盘不报错。D-005 / DATA-MODEL §7 |
| DI-14 | P1 | closed | `group` 保留不渲染；`system` 丢弃警告；未知字段 round-trip。D-003 / DATA-MODEL §5.6-5.7 |
| DI-15 | P1 | closed | 回声/坏 JSON 另存/last-good/合并 UUID/冲突横幅。D-004 / DATA-MODEL §8 |
| DI-16 | P1 | closed | 排序键 + 去重。SEARCH §5.2 / ARCH §4.3 |
| DI-17 | P1 | closed | 1–6 只直达；`Ctrl+C` 原生；`Ctrl+Shift+C` 复制路径。U-007 / UX §5.4 / SEARCH §6 |
| DI-18 | P1 | closed | `ERROR_CANCELLED` 静默；cwd 机制留 spike；失败记已知限制。S-006 / S-007 |
| DI-19 | P1 | closed | `CommandLineBuilder` + 转义单测。D-005 / SECURITY §4 |
| DI-20 | P1 | closed | 实时探测 + 30s/5s 缓存 + 30s 退避。S-004 / SEARCH §8 |
| DI-21 | P2 | closed | 发布清单 + Microsoft 误报申诉；不阻塞开发。RELEASE §3.1 |
| DI-22 | P2 | closed | 口径含 WebView2 子进程；hook→首帧 rAF；p50/p95。TESTING §6 |
| DI-23 | P2 | closed | 首字母进 v0.1；全拼 v0.2。X-012 / SEARCH §5.2 |
| DI-24 | P2 | closed | `<link>` 进 v0.2；v0.1 只做 `/favicon.ico`。D-006 |
| DI-25 | P2 | closed | 会话级全局单实例 + 命名管道。X-013 / D-004 |
| DI-26 | P2 | closed | v0.1.0 收窄为 Ring 切片；List 等进 v0.2。P-005 / U-005 |
| DI-27 | P2 | closed | DEVELOPMENT §14 链本文；README.zh 标题改“启动器”。执行项 |
| DI-28 | P0 | closed | 性能改软目标 + 触发线；口径含子进程与 p95。Q-005 / TESTING §6 |
| DI-29 | P1 | closed | `name: string \| null`；null = 本地化默认。D-002 / DATA-MODEL §2/§4 |
| DI-30 | P1 | closed | 无焦点不显示；首次 activate 前忽略 deactivate。A-005 / T-004 |
| DI-31 | P2 | closed | SECURITY §5 改为 `WM_COPYDATA` + UIPI。SECURITY §5 |
| DI-32 | P2 | closed | T-006 已知限制；spike 实测提权前台 Start 闪现。T-006 / TESTING §5.1 |
