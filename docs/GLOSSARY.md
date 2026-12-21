# 术语表

中英对照。写代码/文档/Issue 时尽量用同一套词，避免“胶囊/条目/分类”混用。

| 中文 | English | 含义 |
|---|---|---|
| Orbit Hub / 环聚 | Orbit Hub | 本项目；Windows 11 启动器 |
| 星环 | ring | 六个胶囊沿圆周排布的主界面 |
| 主环 | main ring | 按下裸 Win 后出现的第一层 |
| 副星环 / 子环 | sub-ring | 选中分类后在原位替换主环的等大星环，胶囊对应条目或固定设置动作 |
| 胶囊 | capsule | 星环上的一个圆形/胶囊形可点击项 |
| 条目 | item | 配置里的一条启动项（folder/url/app/command/system） |
| 分类 | category | 六个固定顶层之一：Files/Websites/Applications/Terminal/Search/Settings |
| 列表主题 | List theme | KRunner 式搜索优先界面；可选主题；v0.2 交付 |
| 搜索浮层 | search overlay | 选中 Search 后出现的输入框 + 结果列表 |
| 策展 | curated | 用户手工放进分类的条目；优先于自动索引 |
| 应用索引 | app index | Start Menu + UWP + App Paths 的已安装应用列表 |
| 文件 provider | file provider | Everything / Listary 提供文件搜索结果；Explorer 是显式兜底动作（`search-ms:`），不是结果源 |
| Provider 徽标 | provider badge | 文件结果上标明来源的标记 |
| 安全模式 | safe mode | 钩子/会话异常后停用 Win 接管的状态 |
| 会话锁 | session lock | 启动写、正常退出删的标记；异常退出后下次启动停用接管 |
| Token 主题 | token theme | 只改颜色/圆角/阴影/字体等 token 的主题；v1 内置 |
| 布局主题 | layout theme | 换整体布局（Ring/List/未来其他）；v1 内置 Ring，List 在 v0.2 |
| 加速入口 | accelerator entry | 裸 Win / Win+S；可降级，失败时退组合键 + 托盘 |
| 便携模式 | portable mode | 检测 `portable.txt`，配置/缓存写 `.\data` |
| 配置 | config | `config.json`，带 `schemaVersion` |
| 分类页 | category page | 设置页里的 Files/Websites/Applications/Terminal 页 |
| 系统项 | system item | 不可编辑的固定动作，如 WinSys Settings / OrbitHub Settings |
| 全局热键 | global hotkey | 系统级快捷键；HotKeys 页管理 |
| 系统触发器 | system trigger | 裸 Win / Win+S，钩子实现，可关不可换裸键 |
| 提权 | elevation | 管理员启动；每次 UAC `runas` |
| LL hook | low-level keyboard hook | `WH_KEYBOARD_LL`，裸 Win/Win+S 的实现方式 |
| 焦点归还 | focus restore | 关闭启动器后把前台窗口还给之前的窗口 |
| 工作区 | work area | 屏幕减去任务栏后的可用区域 |
| 降级 | fallback | 首选 provider/终端/钩子不可用时的替代路径 |
| pending-spike | pending-spike | 方向已定、参数待 spike 验证的决策状态；必须写判据 |
| v1 | v1 | 首个公开发布，等同 v0.1.0（2026-10-26 定义） |
| v0.1.0 | v0.1.0 | 首个公开发布；范围见 `DECISIONS.md` |
| v0.2 | v0.2 | v0.1.0 之后的 backlog 版本 |

## 容易混淆

- **胶囊 vs 条目**：胶囊是 UI 元素；条目是配置数据。一个条目通常渲染成一个胶囊/结果行。
- **分类 vs 子环**：分类是固定的六个顶层；子环是分类打开后的内容层。
- **List 主题 vs 搜索浮层**：List 是可选主界面；搜索浮层是 Search 模式下的列表，两者复用组件但状态不同。
- **安全模式 vs 暂停接管**：安全模式是异常后的自动保护；暂停接管是用户主动从托盘/热键关闭。
- **Token 主题 vs 布局主题**：token 只改样式；布局换结构。v1 只允许内置布局。
- **v1 vs v0.1.0**：同一个东西；v0.2 在 v0.1.0 之后，v1 之后如无特别说明都指 v0.1.0。
- **pending-spike vs locked**：locked 是已定；pending-spike 是方向已定但参数待验证，二者都不是“随便改”。
