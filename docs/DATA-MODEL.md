# 数据模型与配置

> 决策契约：[`../DECISIONS.md`](../DECISIONS.md)
> 相关：[`ARCHITECTURE.md`](ARCHITECTURE.md) · [`UX.md`](UX.md) · [`SEARCH.md`](SEARCH.md)

> [Phase 2 手测](PHASE-2-SMOKE.md)覆盖范围。首版沿用原 schema，启动时解析便携路径、校验配置、保存或读取最近有效副本。手改热重载会刷新 last-good，不回写正在编辑的文件。Phase 3B 设置页支持语言、外观、胶囊名称和内置图标、四类条目及快捷键。沿用原 schema 和 §8 写入规则。新增条目生成 UUID v4，编辑、启停和排序沿用原 ID。未知字段和隐藏的 group 保留，参数逐栏写入 args 数组。

---

## 1. 文件位置

| 内容 | 默认路径 | 便携模式 |
|---|---|---|
| 配置 | `%APPDATA%\OrbitHub\config.json` | `.\data\config\config.json` |
| 配置备份 | `%APPDATA%\OrbitHub\backups\` | `.\data\config\backups\` |
| 自定义图标 | `%APPDATA%\OrbitHub\icons\` | `.\data\icons\` |
| 图标缓存 | `%LOCALAPPDATA%\OrbitHub\icons\` | `.\data\cache\icons\` |
| 日志 | `%LOCALAPPDATA%\OrbitHub\logs\` | `.\data\logs\` |
| UI 状态 | `%LOCALAPPDATA%\OrbitHub\state.json` | `.\data\cache\state.json` |

- 便携模式：exe 同目录存在 `portable.txt` 即启用；不写注册表，自启默认关。
- `--data-dir <path>` 覆盖根目录（测试/高级用户）。
- 配置是**唯一**用户可手改的来源；UI 状态（窗口尺寸/最后设置页）单独放 `state.json`，不算配置。

---

## 2. 顶层结构

```json
{
  "schemaVersion": 1,
  "settings": {},
  "categories": [
    { "id": "files",        "name": null, "icon": { "kind": "lucide", "name": "folder" },      "system": true, "items": [] },
    { "id": "websites",     "name": null, "icon": { "kind": "lucide", "name": "globe" },       "system": true, "items": [] },
    { "id": "applications", "name": null, "icon": { "kind": "lucide", "name": "layout-grid" }, "system": true, "items": [] },
    { "id": "terminal",     "name": null, "icon": { "kind": "lucide", "name": "terminal" },    "system": true, "items": [] },
    { "id": "search",       "name": null, "icon": { "kind": "lucide", "name": "search" },      "system": true, "items": [] },
    { "id": "settings",     "name": null, "icon": { "kind": "lucide", "name": "settings" },    "system": true, "items": [] }
  ]
}
```

- `schemaVersion`：整数，当前 `1`。本轮 schema 变更没有已发布版本，不需要迁移；手写配置里的旧字段按未知字段 round-trip 保留。
- `categories`：必须正好六项，id 和存储顺序固定，显示顺序由 `settings.ringOrder` 指定。名称和图标可改。
- `name`：`null` = 当前语言的默认名；字符串 = 用户改名，**不随语言切换**。
- `icon`：对象形式（见 §6）；分类与条目同一套。
- `search` 和 `settings` 的 `items` 为空；输入框和两个系统动作由后端注入，不能从配置删除。
- 顶层不存 `id`/`name` 之外的 UI 状态；窗口位置不持久化（每次跟随光标）。

---

## 3. Settings

```json
{
  "settings": {
    "language": "system",
    "ringOrder": ["files", "websites", "applications", "terminal", "search", "settings"],
    "hubFirst": false,
    "editorAlwaysOnTop": true,
    "theme": {
      "layout": "ring",
      "mode": "system",
      "accent": "blue",
      "liquidGlass": false,
      "reducedMotion": "system"
    },
    "takeover": {
      "winTap": true,
      "winS": true,
      "gameMode": false,
      "gameExecutables": []
    },
    "hotkeys": {
      "openMainFallback": "Alt+Space",
      "openSearchFallback": null,
      "toggleList": null,
      "openSettings": null,
      "pauseTakeover": null
    },
    "startup": {
      "autostart": false,
      "showOnStart": false
    },
    "search": {
      "everything": { "enabled": true },
      "listary": { "enabled": true, "port": 38431 },
      "excludeUninstall": true,
      "favicons": true,
      "engine": "bing",
      "limits": { "apps": 8, "files": 8, "websites": 4, "web": 1 }
    },
    "terminal": {
      "cwd": "%USERPROFILE%",
      "preferWindowsTerminal": true
    },
    "logging": {
      "level": "info"
    }
  }
}
```

### 3.1 字段说明

| 字段 | 类型/枚举 | 说明 |
|---|---|---|
| `ringOrder` | 六个分类 ID 的排列 | 按顺时针位置保存，每个 ID 恰好一次。旧配置缺省沿用分类数组顺序 |
| `hubFirst` | boolean | 为真时环聚设置排在 Windows 设置之前，缺省 false |
| `editorAlwaysOnTop` | boolean | 编辑模式窗口置顶，缺省 true。关闭后其他应用可遮挡编辑窗口，普通模式仍置顶 |
| `language` | `system` / `zh-CN` / `en-US` | 首次跟系统；设置页可覆盖 |
| `theme.layout` | `ring` / `list` | v0.1 只实现 `ring`；`list` 值接受但回退 `ring` + 警告 |
| `theme.mode` | `system` / `light` / `dark` | |
| `theme.accent` | 内置强调色 | 默认 `blue`（青蓝），可选 `violet` / `emerald`（青瓷） / `amber` / `rose` / `slate` / `monet`。最后一项根据 Wallpaper Engine 本地图片或预览、Windows 壁纸依次尝试生成深浅配色。读取失败时临时使用 `blue`，不改写选择。旧版不认识新枚举值，降级前先选择固定预设。 |
| `theme.liquidGlass` | boolean | 实验性星环、搜索和编辑组件材质，默认 false。旧配置缺省时关闭，设置页切换后自动保存 |
| `theme.reducedMotion` | `system` / `reduce` / `allow` | 跟随系统默认 |
| `takeover.winTap` | boolean | 是否接管裸 Win |
| `takeover.winS` | boolean | 是否接管 Win+S |
| `takeover.gameMode` | boolean | 全屏游戏期间暂停唤起快捷键，缺省 false |
| `takeover.gameExecutables` | string[] | 自选游戏 EXE 的完整盘符路径，缺省空数组。只比较前台进程路径，不启动、不探测文件。关闭游戏模式后保留 |
| `hotkeys.openMainFallback` | combo / null | 主环兜底；默认 `Alt+Space`；不允许裸键 |
| `hotkeys.openSearchFallback` | combo / null | Search 的普通组合；默认 null（Win+S 是系统触发器） |
| `hotkeys.toggleList` | combo / null | 切换 Ring/List；v0.2 前隐藏/无效 |
| `hotkeys.openSettings` | combo / null | 打开设置 |
| `hotkeys.pauseTakeover` | combo / null | 暂停/恢复 Win 接管 |
| `startup.autostart` | boolean | 写 HKCU Run；便携模式默认关 |
| `startup.showOnStart` | boolean | 启动时是否显示主环；默认 false |
| `search.everything.enabled` | boolean | 用户可禁用 |
| `search.listary.enabled` | boolean | |
| `search.listary.port` | 1–65535 | 默认 38431 |
| `search.excludeUninstall` | boolean | 默认开启，过滤应用索引中的卸载项 |
| `search.favicons` | boolean | 默认开启，仅新增网站或手动刷新时允许联网。关闭后可读本地缓存 |
| `search.engine` | `bing` / `google` / `duckduckgo` / `baidu` | Web 行默认引擎 |
| `search.limits` | 正整数 | 3D 按 8/8/4/1 封顶，设置页只读。旧配置缺少新开关时使用默认值，schemaVersion 不变 |
| `terminal.cwd` | 路径/环境变量 | 默认 `%USERPROFILE%` |
| `terminal.preferWindowsTerminal` | boolean | 没装则自动 conhost |
| `logging.level` | `error` / `warn` / `info` / `debug` | 默认 `info` |

> `search.provider` 已删除（2026-10-26）：provider 只能启用/禁用，按固定优先级 Everything → Listary → Explorer；Explorer 是显式动作，不是结果源。

### 3.2 Combo 语法

- 规范形式：`Alt+Space`、`Ctrl+Shift+K`、`Alt+F9`。
- 修饰键：`Ctrl` / `Alt` / `Shift`；v1 兜底组合不使用裸 Win（Win+key 保留给系统触发器）。
- 普通组合至少包含 Ctrl（或 Control）、Alt、Shift 之一，以 + 连接，忽略大小写及分隔符两侧空格。主键支持 A–Z、0–9、F1–F24（保留 F12）、Space、Tab、Enter、Esc、Home、End、Insert、Delete、方向键（Left/Right/Up/Down）、PageUp、PageDown。Win 触发器单独配置。
- 拒绝裸键、重复修饰键及多个生效动作共用同一组合。系统注册冲突仅影响对应动作，保留配置并提示。toggleList 不参与注册。
- 保留应用内组合键，包括 Ctrl 搭配 Enter、↑、↓、A、C、V、X，Ctrl+Shift+C，以及 Shift 搭配 Enter、Tab、空格、方向键、Home、End、字母或数字。快捷键编辑器拒绝保存这些绑定。读取旧配置或手改文件时保留原值，给出警告并跳过该组合的全局注册，其他配置正常加载。
- 注册失败或与另一动作重复时，设置页就地报错，不静默覆盖。

---

## 4. Category

```json
{
  "id": "files",
  "name": null,
  "icon": { "kind": "lucide", "name": "folder" },
  "system": true,
  "items": []
}
```

| 字段 | 说明 |
|---|---|
| `id` | 固定六值之一 |
| `name` | `null` = 当前语言默认名；字符串 = 用户改名（不随语言切换） |
| `icon` | 对象形式：`{ "kind": "lucide", "name": "<lucide-name>" }` / `{ "kind": "asset", "id": "<id>" }` |
| `system` | 恒为 `true`；v1 不开放增删 |
| `items` | 该分类的条目；search/settings 为空 |

- 六个分类在数组中的位置不动。编辑模式排序只修改显示顺序，配置版本仍为 1。
- 副环按 UUID 调整启用项顺序，停用项和隐藏 group 留在原位置。超过八项时按当前可见位置补位，允许跨数组末尾。设置框也支持上移、下移。
- `settings` 的两个系统动作不在这里；由后端固定注入。
- `search` 的输入框不由 items 表示。

---

## 5. Item

### 5.1 公共字段

```json
{
  "id": "6f1c2a6e-7a3b-4c5d-9e10-2b3c4d5e6f70",
  "type": "folder",
  "name": "Projects",
  "icon": { "kind": "auto" },
  "keywords": ["code", "work"],
  "enabled": true
}
```

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | 是 | UUID；稳定，不随改名变化 |
| `type` | 是 | `folder` / `url` / `app` / `command` / `system` |
| `name` | 是 | 显示名，非空 |
| `icon` | 否 | 缺省 `auto`；见 §6 |
| `keywords` | 否 | 额外搜索关键词 |
| `enabled` | 否 | 默认 true；false 时不显示/不索引 |
| `subtitle` | 否 | 可选副标题；默认由目标生成 |

### 5.2 folder

```json
{
  "type": "folder",
  "path": "D:/Projects",
  "openInNewWindow": false
}
```

- `path` 必须是绝对路径；`%USERPROFILE%` 等少量环境变量可展开。
- v1 用 Explorer 打开；替代文件管理器 v0.2。
- `openInNewWindow` 可选，默认 false。

### 5.3 url

```json
{
  "type": "url",
  "url": "https://github.com",
  "icon": { "kind": "auto" }
}
```

- 仅 `http` / `https`。
- `icon.kind=auto` → favicon；可改 `asset:<id>`。
- 默认浏览器打开；每项指定浏览器 v0.2。

### 5.4 app

```json
{
  "type": "app",
  "target": "C:/Program Files/Example/Example.exe",
  "args": ["--new-window"],
  "cwd": "C:/Users/me",
  "runAsAdmin": false,
  "origin": "manual",
  "aumid": null
}
```

- `target`：exe/lnk 路径，或 UWP 的 `aumid`。
- `args`：字符串数组；用户输入永不插值进命令行，按 `CommandLineToArgvW` 规则转义。
- `cwd`：可选；默认 `%USERPROFILE%`；管理员启动时也要传递。
- `runAsAdmin`：每次 UAC。
- `origin`：`manual`（手加）或 `imported`（设置页从应用索引导入）；索引项不写进配置，除非用户在设置页导入。
- UWP 用 `aumid`，由应用索引/AppsFolder 提供；`target` 可为空。

### 5.5 command（终端）

```json
{
  "type": "command",
  "shell": "powershell",
  "args": [],
  "cwd": "%USERPROFILE%",
  "runAsAdmin": false
}
```

- Phase 3C 首次创建配置时写入四个可编辑的终端条目，各有独立 UUID。已有配置保持原样。终端页可按 shell、权限、空参数和默认工作目录补齐缺项，保留已有名称、顺序和停用状态。
- `shell`：`cmd` / `powershell` / `pwsh`；v1 四默认项 = cmd / powershell / cmd(admin) / powershell(admin)。
- `pwsh` 仅当安装时可选；不是默认第五项。
- `args`：字符串数组。
- `cwd`：默认 `%USERPROFILE%`；管理员启动时也要传递。
- `runAsAdmin`：每次 UAC。

### 5.6 system

```json
{
  "type": "system",
  "action": "win-settings",
  "name": "WinSys Settings"
}
```

- `action`：`win-settings`（`ms-settings:`）/ `orbithub-settings`（进入编辑模式）。
- 仅 Settings 子环使用；由后端注入，配置不持久化；不可编辑/删除。
- 手写配置里出现 `system` 项：丢弃 + 校验警告（不崩溃、不渲染）。

### 5.7 保留类型

`group` 在 schema 中保留给 v0.2 的嵌套组；v1 设置页不暴露创建入口，ring 只渲染两级。若手写配置出现 `group`，v1 读取时**保留原样、不渲染、给校验警告**，不崩溃；GUI 保存时 round-trip 保留未知字段。

---

## 6. 图标引用

```json
{ "kind": "auto" }
```

```json
{ "kind": "lucide", "name": "folder" }
```

```json
{ "kind": "asset", "id": "a1b2c3d4" }
```

| kind | 行为 |
|---|---|
| `auto` | folder/app → Shell 图标；url → `/favicon.ico`；command → Lucide `terminal`；system → 内置 |
| `lucide` | Lucide 图标名；用于分类/终端/系统 |
| `asset` | `%APPDATA%\OrbitHub\icons\<id>.png`（或便携 `.\data\icons`）；添加时复制，保证可迁移 |

- 分类和条目使用同一套对象格式（不再有 `lucide:folder` 字符串简写）。
- favicon 抓取（v0.1）：`<origin>/favicon.ico`，3s 超时，跟随重定向，直连；失败字母头像；可关闭。
- `<link rel=icon>` 解析、响应大小上限、apple-touch-icon 进 v0.2。
- 缓存 key：目标路径/URL + mtime/hash；清理 orphan。

---

## 7. 校验

保存/导入时：

- `schemaVersion` 支持；未来版本拒绝并保留文件。
- 六类 id 恰好一次，存储顺序固定，显示顺序也必须是六类的完整排列；`name` 为 `null` 或非空字符串；图标引用合法。
- Item id 唯一；type 合法；名称非空；`app.origin ∈ manual|imported`。
- folder：绝对路径；存在性在保存时警告、启动时确认；网络盘/移动盘/未挂载 VHD 不视为错误。
- url：http/https；URL 解析失败报错。
- app：`target` 或 `aumid` 至少一个；exe/lnk 存在性警告（不阻断）；args 全是字符串。
- command：shell 枚举；cwd 可展开；pwsh 未安装时警告。
- system：配置中出现时丢弃 + 警告（系统项由后端注入）。
- group：保留原样、不渲染 + 警告；未知字段 round-trip 保留。
- 重复目标：警告，不阻断。
- 图标 asset：存在、在 icons 目录内、无路径穿越。
- 错误定位到字段路径（如 `categories[0].items[2].url`），设置页 inline 显示。

**失败策略：** 保留上一份 good config；不覆盖；弹 toast；设置页显示错误。手改坏 JSON 不应白屏。

---

## 8. 生命周期

```text
load config.json
  → parse JSON
  → schemaVersion? migrate (backup first)
  → validate
  → last-good? use; else defaults + error
  → watch file (debounce 300ms)
  → on change: parse/validate → swap or keep last good
```

- 写入：临时文件 + rename；写前备份当前 good（最多保留 10 份）。
- 自身写入回声：记录 path+mtime+size+hash，500ms 宽限内忽略 watcher 事件。
- 磁盘文件无效时从 GUI 保存：先另存 `config.invalid-<ts>.json`，再写新配置。
- last good 固定存 `backups/last-good.json`；首次启动没有 last good 时用默认配置。
- 导入：schema 校验 + 迁移 + 冲突提示（覆盖/合并）；合并时冲突 UUID 重新生成并报告数量；导入前备份。
- 设置页冲突：无未保存修改 → 自动重载；有修改 → 横幅“重新加载 / 覆盖保存”，不静默覆盖手改。
- 导出：当前配置 + `schemaVersion`；可选包含自定义图标？
  - v1 导出 JSON；图标不打包，跨机需手动复制（v0.2 再考虑 zip）。
- 迁移：逐版本函数；不可逆迁移要备份。

---

## 9. 环境变量与路径

- 支持展开：`%USERPROFILE%`、`%APPDATA%`、`%LOCALAPPDATA%`、`%PROGRAMFILES%`、`%PROGRAMFILES(X86)%`、`%WINDIR%`、`%TEMP%`。
- 其他变量原样保留，不递归展开。
- 路径统一存正斜杠或反斜杠都接受；写入时保留用户输入。
- 不允许 `..` 逃出 icons/cache 目录。

---

## 10. 完整示例

```json
{
  "schemaVersion": 1,
  "settings": {
    "language": "system",
    "editorAlwaysOnTop": true,
    "theme": { "layout": "ring", "mode": "system", "accent": "blue", "liquidGlass": false, "reducedMotion": "system" },
    "takeover": { "winTap": true, "winS": true, "gameMode": false, "gameExecutables": [] },
    "hotkeys": { "openMainFallback": "Alt+Space", "openSearchFallback": null, "toggleList": null, "openSettings": null, "pauseTakeover": null },
    "startup": { "autostart": true, "showOnStart": false },
    "search": {
      "everything": { "enabled": true },
      "listary": { "enabled": true, "port": 38431 },
      "excludeUninstall": true,
      "favicons": true,
      "engine": "bing",
      "limits": { "apps": 8, "files": 8, "websites": 4, "web": 1 }
    },
    "terminal": { "cwd": "%USERPROFILE%", "preferWindowsTerminal": true },
    "logging": { "level": "info" }
  },
  "categories": [
    {
      "id": "files",
      "name": null,
      "icon": { "kind": "lucide", "name": "folder" },
      "system": true,
      "items": [
        { "id": "11111111-1111-4111-8111-111111111111", "type": "folder", "name": "Projects", "path": "D:/Projects", "icon": { "kind": "auto" }, "keywords": ["code"], "enabled": true }
      ]
    },
    {
      "id": "websites",
      "name": null,
      "icon": { "kind": "lucide", "name": "globe" },
      "system": true,
      "items": [
        { "id": "22222222-2222-4222-8222-222222222222", "type": "url", "name": "GitHub", "url": "https://github.com", "icon": { "kind": "auto" }, "enabled": true }
      ]
    },
    {
      "id": "applications",
      "name": null,
      "icon": { "kind": "lucide", "name": "layout-grid" },
      "system": true,
      "items": []
    },
    {
      "id": "terminal",
      "name": null,
      "icon": { "kind": "lucide", "name": "terminal" },
      "system": true,
      "items": [
        { "id": "33333333-3333-4333-8333-333333333333", "type": "command", "name": "PowerShell", "shell": "powershell", "args": [], "cwd": "%USERPROFILE%", "runAsAdmin": false, "icon": { "kind": "lucide", "name": "terminal" }, "enabled": true }
      ]
    },
    { "id": "search", "name": null, "icon": { "kind": "lucide", "name": "search" }, "system": true, "items": [] },
    { "id": "settings", "name": null, "icon": { "kind": "lucide", "name": "settings" }, "system": true, "items": [] }
  ]
}
```

> 示例只展示结构，不是默认配置。`name: null` 表示未改名（显示当前语言默认名）；默认配置由脚手架提供，terminal 四胶囊、窗口/索引状态等以实际实现为准。

---

## 11. 安全与边界

- `command`/`app` 可以执行程序；只在用户显式 Enter/点击时执行，搜索/加载不执行。
- 用户输入永不插值进命令行；`args` 是数组，按 `CommandLineToArgvW` 转义；cmd 元字符单独处理；终端 shell 是白名单。
- 管理员项每次 UAC；配置不能声明“整个应用提权”。
- 配置导入是数据，不是代码；不加载远程资源。
- 不记录完整命令行到日志（可能含敏感参数）；需要时脱敏。
