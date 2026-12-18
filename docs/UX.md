# 交互与视觉设计

> 对应状态机：[`diagrams/orbit-hub-state.html`](diagrams/orbit-hub-state.html)
> 决策契约：[`../DECISIONS.md`](../DECISIONS.md)

> [Phase 2 手测](PHASE-2-SMOKE.md)覆盖范围。首版仅实现静态六胶囊星环、Win+S 搜索占位与只读设置。左键点窗内关闭，Esc 从搜索回主环再关闭。下文完整交互按后续批次验收。

---

## 1. 设计原则

1. **鼠标优先，但不牺牲键盘。** Windows 上鼠标使用频率高；星环要可点、可滚、可回退，同时 1–6/方向/Enter/Esc 完整可用。
2. **星环是浏览，List 是搜索。** 两者共享数据和状态机，不各写一套。
3. **少动效，动得准。** 待机只呼吸，不做持续 360° 旋转；动画服务于空间关系。
4. **可预期。** 六类顺序固定、位置固定、1–6 固定；用户改名称/图标不改变位置。
5. **不打断。** 全屏不弹、焦点归还、点外关闭、无全屏遮罩。
6. **可退化。** reduced motion、高对比度；读屏用户的 List 逃生通道在 v0.2 交付（v0.1 不承诺读屏，见 §10）。

### 1.1 应用图标

<img src="assets/orbit-hub.svg" width="128" height="128" alt="青蓝至紫色的开口轨道环绕六边形四芒星，右上方有一颗青色卫星">

定稿采用第五版。开口轨道构成 Orbit 的首字母 O，中心的六边形与四芒星代表 Hub，六个顶点呼应六类胶囊。应用图标保留透明底和核心周围的留白。启动器主环仍按 §3.1 保持中心留空。

以 [SVG 源文件](assets/orbit-hub.svg) 为准。修改后同步生成 [Windows ICO](assets/orbit-hub.ico)，保留 16、20、24、32、40、48、64、80、96、128、256 px 共 11 种正方形尺寸。

---

## 2. 六胶囊

| # | 胶囊 | 二级内容 | 设置页 | 说明 |
|---|---|---|---|---|
| 1 | Files | 文件夹条目 | Files | 只放文件夹；不在 Search 里重复 |
| 2 | Websites | 网页条目 | Websites | 只放 URL；默认浏览器打开 |
| 3 | Applications | 应用条目 | Applications | `.lnk`/`.exe`/UWP；索引覆盖全量应用 |
| 4 | Terminal | cmd / PowerShell × 普通/管理员 | Terminal | 优先 Windows Terminal |
| 5 | Search | 单输入 + 结果浮层 | Search | 系统输入，不是收藏夹 |
| 6 | Settings | WinSys Settings / OrbitHub Settings | General → Capsules | 两个固定系统项 |

- 名称、图标可改；**顺序和数量锁死**。
- 默认标签英文；用户改名后不随语言切换。
- Settings 子环两个系统项固定，不进入条目编辑器。
- 空分类子环显示“还没有条目，去设置里添加”。

**位置：** 按上面的数组顺序顺时针均分 360°；1–6 与位置绑定。具体起始角度在视觉阶段定，但顺序不变。

---

## 3. 星环模式（Ring）

### 3.1 布局

- 六个胶囊沿圆周排布，中心留空（不放 logo，避免遮挡）。
- 胶囊 = 图标 + 短标签；hover/选中时展开成 pill，显示完整名称。
- 子环从父胶囊角度展开；父环变暗但仍可见，作为“返回”的空间锚点。
- 子环 ≤8 项静态排布；>8 项启用滚轮/方向键旋转，选中项放大。
- 结果/错误 toast 出现在环下方，不遮挡胶囊。

### 3.2 鼠标

- **hover**：只高亮，不进入、不执行。
- **单击**：进入子环；叶子项单击执行。
- **滚轮**：子环 >8 项时旋转；主环不旋转。
- **右键**：返回上一级。
- **点环外**：窗口内透明区 = 关闭并吞掉这次点击；窗口外 = 穿透并关闭（v1 不挂第二个全局钩子）。
- **拖拽甩出**：v0.2，不做。

### 3.3 键盘

| 键 | 行为 |
|---|---|
| `1`–`6` | 直接进入对应主胶囊 |
| `↑` `↓` / `←` `→` | 在子环中旋转/移动选择 |
| `Enter` | 进入子环 / 执行叶子 |
| `Esc` | 子环 → 主环；主环 → 关闭；Search 空查询 → 主环 |
| `Backspace` | 返回上一级（文本输入除外） |
| 字母输入 | 进入 Search，首字符保留（主环上 `1`–`6` 只做直达，不进入搜索） |
| `Tab` | 在 Search 结果组之间移动（可选） |

### 3.4 关闭与回退

- 再按 Win：子环 → 主环；主环 → 关闭；Search 中 → 主环（再按关闭）。
- Win+S：从任意环状态切到 Search；Search 已打开时再按 = 聚焦输入（不关闭）。
- Search 中 Esc（空查询）→ 主环；主环 Esc → 关闭。
- 失焦、点外、Esc 均关闭；关闭后焦点归还上一个窗口。窗口外点击会穿透到下层应用，窗口内透明区的点击被吞掉。
- 全屏独占应用前台时默认不弹；可配白名单。

### 3.5 出现位置

- 以**光标为圆心**出现；读取光标所在显示器与 DPI。
- 用工作区（扣任务栏）clamp；超出边界整体平移；仍放不下缩到 0.85。
- 出现后**固定**，不持续跟随鼠标。
- 动画：原地 scale 0.92→1 + fade；不做从屏幕中心飞入。
- 焦点：获取失败时重试一次；仍失败**不显示** + toast（宁可不弹，也不弹一个吃不掉键盘的窗口）。

### 3.6 动效

| 场景 | 规格 |
|---|---|
| 待机呼吸 | 1.0↔1.015，6s，错峰 0.2s |
| 轨道高光 | 12s 缓慢绕行 |
| hover | 抬升 2px、scale 1.06、图标增亮，140ms |
| 选中 | 胶囊展开 pill，环偏转 2–3° |
| 子环展开 | 从父胶囊角度，20ms stagger |
| 开关场 | 0.92→1 弹簧 + 模糊淡入 |
| 搜索 | 环收缩，输入条展开 |
| reduced motion | 全部退化为 fade；停止待机/高光 |

窗口隐藏时暂停待机动画；不做持续 360° 旋转。

### 3.7 背景

- 无全屏遮罩/桌面模糊；只给环局部阴影/光晕 + GPUI 半透明底盘。v0.1 不做桌面模糊（局部 Acrylic 进 v0.2 评估）。
- v1 不做逐像素穿透；窗口内透明区点击 = 关闭并吞掉，窗口外穿透。
- 不抢全屏游戏焦点；不做全局 Alt 注入等 hack。

---

## 4. List 主题

List 是可选主题（不是 v1 默认主界面），KRunner 式搜索优先。**v0.2 交付；v0.1 只有 Ring。**

### 4.1 空状态

- 居中搜索框 + 六类 chips：Files / Websites / Applications / Terminal / Search / Settings。
- 不显示最近使用/历史（v1）。
- 点 chip：展示该类条目列表，带返回；Search chip 聚焦输入；Settings chip 显示两个系统项。

### 4.2 搜索状态

- 输入即搜；结果分组同 Search 浮层。
- ↑↓ 选择，Enter 打开，Esc 清空/返回 chips。
- 与 Ring 共用状态机、搜索、排序、动作。

### 4.3 主题切换

- 设置 → Appearance：Ring / List（List 随 v0.2；v0.1 只有 Ring）。
- HotKeys 可绑定“切换 Ring/List”（v0.2；v0.1 隐藏，默认未绑定）。
- 托盘不提供主题切换。

---

## 5. Search 浮层

### 5.1 进入

- 裸 Win 后点 Search 胶囊；
- Win+S；
- 任意环上直接打字（首字符不丢）。

### 5.2 形态

- Search 子环只出现一个输入胶囊；获得焦点后展开为搜索栏。
- 六胶囊收缩淡出；结果是列表浮层（复用 List 组件）。
- 搜索栏在光标附近，结果向下展开；窗口不跳到屏幕中心。
- Search 已打开时再按 Win+S：聚焦输入，不关闭；Win 回主环；Esc 空查询回主环。

### 5.3 分组与上限

| 组 | 内容 | 上限 |
|---|---|---|
| Apps | 策展应用 + 应用索引 | 8 |
| Files | provider 文件/文件夹 | 8 |
| Websites | 策展网页 | 4 |
| Web | URL / 搜索引擎兜底 | 1 |

- 空组隐藏。
- 组顺序固定：Apps → Files → Websites → Web。
- 排序：组序 → matchTier（exact/prefix/word-prefix/fuzzy）→ curated > indexed → 名称长度；策展/索引按目标去重。
- 文件结果带 provider 徽标（Everything/Listary；Explorer 是动作，不产生内联结果）。

### 5.4 动作

| 输入 | 行为 |
|---|---|
| `Enter` | 打开 |
| `Shift+Enter` | 打开所在文件夹（文件/文件夹/应用） |
| `Ctrl+Enter` | 管理员启动（应用/终端） |
| `Ctrl+Shift+C` | 复制路径/URL（`Ctrl+C` 保留输入框原生复制） |
| 右键 | 同动作菜单 |
| `Esc` | 清空；空查询时回主环 |

v1 不做最近使用、搜索历史、pin。

### 5.5 Web

- 查询像 URL → “打开 <url>”；
- 否则最后一行“用 Bing 搜索 …”；
- 默认 Bing，可换 Google / DuckDuckGo / Baidu；
- 只有用户选择 Web 行才打开默认浏览器；**不自动联网**。

### 5.6 IME

- 中文输入法组合期间不触发搜索、不响应 Enter 执行；
- Enter 只确认候选；
- compositionend 后再按防抖查询。

### 5.7 Provider 提示

- 无 provider：Files 组顶部“安装 Everything 获得即时文件搜索”+ 官方链接；
- 已安装任意一个：不提示；
- 失败：状态卡片 + 可重试，不阻塞 Apps/Websites/Web。

---

## 6. 设置页 IA

普通窗口，左侧固定侧边栏：

```text
General
Files
Websites
Applications
Terminal
Search
HotKeys
Appearance
关于 / About
```

### 6.1 General

- **Capsules**：六类名称/图标（顺序/数量锁死）。
- 开机自启（可选；开启 Win 接管时建议开）。
- 语言：简体中文 / English，即时生效。
- 启动行为：默认只驻留托盘；可改为启动时显示主环。
- 便携模式信息（只读）。
- 更新检查（v0.2 占位/隐藏）。

### 6.2 分类页

Files / Websites / Applications / Terminal 共用结构：

- 条目列表：图标、名称、目标、类型、管理员标记；
- 添加/编辑/删除/排序（v0.1 用上/下移按钮；条目拖拽排序进 v0.2）；
- 类型化编辑器：folder 路径；url + favicon/手动图标；app 目标 + args + cwd + 管理员；command shell + args + cwd + 管理员；
- 测试按钮；
- 校验错误 inline；
- 空状态提示。

Terminal 页额外：默认 cwd、四默认项说明、PowerShell 7 自定义项。

Applications 页额外：刷新应用索引、排除 uninstall/卸载（默认开）。

### 6.3 Search

- Provider 卡片：Everything（IPC）/ Listary；状态、Test、启用/禁用；不提供 `provider` 手选；
- Everything 管理员运行时提示“安装 Service + 普通权限运行”，不引导开 HTTP Server；
- Listary 端口（默认 38431）+ 开启说明；
- 默认搜索引擎；
- 结果条数（默认 8/8/4/1，v1 只读或有限可调）；
- Explorer 兜底说明 + 官方下载链接。

1b [设置测试窗](../spikes/harness/gpui-window/WINDOW-PROVIDER.md)通过托盘或 `--settings` 打开，关闭后探针继续驻留。单测 Everything、查缓存、空结果样本均不访问 Listary。双服务按钮额外探测本机 38431 端口。缓存命中只展示状态。无可用来源时可手动打开资源管理器。图标区域固定占位，网站示例仅点击联网刷新时请求，失败显示 R。尺寸和缓存随退出清空。

### 6.4 HotKeys

| 动作 | 默认 | 系统触发器 |
|---|---|---|
| 打开主环 | Win 单击 | 可关 |
| 打开 Search | Win+S | 可关 |
| 切换 Ring/List（v0.2；v0.1 隐藏） | 未绑定 | — |
| 打开 OrbitHub Settings | 未绑定 | — |
| 暂停/恢复 Win 接管 | 未绑定 | — |

- 普通组合走 `RegisterHotKey`；系统触发器只有 Win/Win+S。
- 原生开始菜单打开时，Win 和 Win+S 由 Windows 处理。菜单关闭后新按键恢复原设置，放行时不显示焦点失败提示。
- 游戏模式可自动识别系统报告的 Direct3D 全屏，也可手动指定 EXE。指定程序在前台且客户区覆盖整个显示器时生效。此时禁用全部唤起快捷键，系统和游戏仍可响应这些按键。从游戏打开开始菜单或系统搜索，连续按 Win、Win+S 仍交给系统，直到离开这些界面。返回全屏游戏继续禁用，切到普通应用或窗口化后按原设置恢复。Alt+Space 被占用时提示冲突。
- 1b 探针的游戏模式默认关闭。托盘点 Game mode 切换，Add game EXE 添加并启用，Clear custom games 清空自选列表并保留自动检测。选择仅本次运行有效。
- 每个动作可另绑一个普通组合；打开 Search 的普通组合默认未绑定。
- 冲突检测 + 重置默认。
- 环内 1–6/方向/Enter/Esc 固定。

### 6.5 Appearance

- Ring / List（List 随 v0.2；v0.1 只显示 Ring）；
- Dark / Light / System；
- 强调色；
- token 预览（v0.2）；
- reduced motion（跟随系统 + 手动覆盖）。

### 6.6 关于

- 版本/构建；
- MIT、GitHub；
- 第三方组件/致谢（NyxNiri/Orbit 灵感）；
- 日志目录/复制诊断；
- 快捷键速查。

### 6.7 编辑边界

- v1 只在设置里编辑；环上不做拖拽/内联编辑。
- v0.2 才加“把文件夹/URL 拖到胶囊上”。
- 六类顺序/数量不可改；条目可排序。

---

## 7. 托盘

四项：

1. 显示启动器
2. OrbitHub 设置
3. 暂停 / 恢复 Win 接管
4. 退出

主题/语言/自启不在托盘；避免两套入口不同步。

---

## 8. 主题与 token

- v1 目标是两套内置布局：Ring / List；v0.1 只交付 Ring。
- token：颜色、圆角、阴影、字体、图标风格、动效强度。
- 内置 Dark / Light / System + 强调色。
- 不做第三方布局代码；未来 token 包只能改 token，不能执行 JS/XAML。
- 所有组件用 共享 Rust 主题 token；不硬编码颜色/圆角。

---

## 9. 语言

- 首次启动跟 Windows 显示语言：`zh-*` → 简体中文，其他 → English。
- 设置页可覆盖；切换即时生效，不重启。
- 六类默认名是 `null`（显示当前语言默认名）；用户改名后存字符串，不随语言变。
- 设置页/提示/错误/About 全本地化。
- 缺失 key 回退英文。

---

## 10. 可访问性

- 键盘全可达；焦点环可见。
- `prefers-reduced-motion`：停止呼吸/高光/stagger，只保留 fade。
- 高对比度 token。
- 胶囊/结果有 ARIA label；图标 decorative。
- 读屏逃生舱随 List 主题在 v0.2 提供；v0.1 不承诺读屏可用（README/About 写明），但保留键盘可达、焦点可见、reduced motion、高对比度。
- 动效不阻塞输入；搜索/启动不依赖动画完成。

---

## 11. v0.2 交互 backlog

- List 主题（含读屏逃生舱）；
- 局部 Acrylic 模糊（先验证与透明窗口共存）；
- 条目拖拽排序；
- 全拼（首字母已在 v0.1）；
- 按住拖拽甩出执行（Orbit 风格）；
- 拖文件夹/URL 到胶囊；
- recents / 搜索历史 / pin；
- 顶层胶囊自定义；
- token 主题包；
- 每项指定浏览器/文件管理器；
- Windows Search 结果；
- 触摸/平板手势（与 Android 无关）。

---

## 12. 状态机

见 [`diagrams/orbit-hub-state.html`](diagrams/orbit-hub-state.html)。核心状态：

`隐藏 → 主环 → Search / 子环 → 启动中 → 已收起`；异常 → `安全模式` → 重启回 `隐藏`。

Win+S 从主环/子环进入 Search；Search 内再按 Win+S 聚焦输入（状态不变），按 Win 回主环，Esc 空查询回主环。Ring 和 List 共用这套状态；List 的 chips/category view 是主环/子环的另一种渲染（List 在 v0.2 交付）。
