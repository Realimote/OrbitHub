# 图源与重生成

这里存放两张图的 **Archify JSON 源文件与生成的交互 HTML**。HTML 是生成产物，不要手改。

| 源文件 | 产物 | 类型 |
|---|---|---|
| [`orbit-hub-runtime.architecture.json`](orbit-hub-runtime.architecture.json) | [`orbit-hub-runtime.html`](orbit-hub-runtime.html) | architecture |
| [`orbit-hub-state.lifecycle.json`](orbit-hub-state.lifecycle.json) | [`orbit-hub-state.html`](orbit-hub-state.html) | lifecycle |

## 重生成

先找到本机安装的 `archify.mjs`（Archify skill/CLI 的 `bin/archify.mjs`），然后：

```bash
ARCHIFY=/path/to/archify.mjs

node "$ARCHIFY" finalize architecture \
  docs/diagrams/orbit-hub-runtime.architecture.json \
  docs/diagrams/orbit-hub-runtime.html \
  --quality showcase --json

node "$ARCHIFY" finalize lifecycle \
  docs/diagrams/orbit-hub-state.lifecycle.json \
  docs/diagrams/orbit-hub-state.html \
  --quality showcase --json
```

- `meta.output` 已指向本目录 HTML（路径相对仓库根，即 `docs/diagrams/…`）。
- 生成后检查 `*.finalize.json` 收据与 `validate / deliver / check / browser-check`。
- 可选：`visual-check <html> --out-dir <dir>` 生成截图，再目检 1440×900 与 2048×1320。
- 当前图由 Archify showcase 校验通过；`docs/assets/` 是 文档索引预览图。
- 2026-11-22：两张 HTML 从根目录 relocation 到本目录，**图内容未变**（仍是 2026-10-25 通过校验的渲染）。仅改 `meta.output` 与链接，未重生成；重生成需本机有真实浏览器（`browser-check` 门禁），只在改图语义时才需要。

- 2026-12-16：用 Archify 3.3.0 更新运行时图的 Win 键路由、GPUI 视图与进程内 Rust 接口，重生成 文档索引预览图，showcase 四项校验通过。放行不产生窗口状态转移，生命周期图保持不变。

- 2026-12-24：补充环侧编辑模式和托盘入口，生命周期图源按 Archify 3.3.0 要求升级至 schema 3。两图均通过 showcase 和 visual-check。

- 2026-12-26 更新状态图。完成编辑回到原位普通主环，关闭主环再归还焦点。已用 Archify 重新生成 HTML 和预览图，检查明暗主题与两种视口。

## 编辑规则

- 改语义/节点/连线 → 改 JSON，不直接改 HTML。
- 改完同步 `docs/ARCHITECTURE.md` / `docs/UX.md` / `DECISIONS.md`（如涉及决策）。
- 不把 `.archify/` 工作目录提交；本目录的 HTML + JSON 是交付物。
- 图是设计说明，不是运行时依赖；应用代码不读取这些 HTML/JSON。

## 已知取舍

- 为了在 1440×900 下完整显示图本体，v1 图未放说明卡片；说明在 `docs/`。
- 查看器底部的“节点索引”是辅助面板，在 900px 高视口下可能位于折叠线以下；图本体不受影响。
