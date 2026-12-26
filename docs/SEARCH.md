# 搜索与启动

> 决策契约：[`../DECISIONS.md`](../DECISIONS.md)
> 交互：[`UX.md`](UX.md) · 架构：[`ARCHITECTURE.md`](ARCHITECTURE.md)

---

[Phase 3D 手测](PHASE-3D-SMOKE.md)覆盖真实产品。应用、收藏网站与网页动作在本地构造。仅网页动作存在时默认不选中，按方向键选择再回车或直接点击。文件结果到达后保留用户选中的目标。右键在行内显示支持的动作。操作前同时校验查询代次和选中目标，点击菜单行留白只收起菜单。应用索引和文件服务需 Windows 11 24H2 验证。

## 1. 目标与非目标

**目标：**

- 输入即搜应用/文件/网页；键盘和鼠标动作一致。
- 应用结果覆盖“没策展但已安装”的应用。
- 文件搜索用本机最快的 provider；没有 provider 时有明确降级。
- 搜索不联网、不自动启动第三方、不内置 NTFS 索引。

**非目标（v1）：**

- Windows Search / SystemIndex；
- 自建文件索引；
- 多 provider 结果合并/去重；
- 最近使用、搜索历史、pin；
- 搜索语法前缀（`f:`、`w:` 等）；
- 网络搜索建议/联想。

---

## 2. 查询管线

```text
input
  → IME composition guard
  → debounce (local 120ms / files 250ms)
  → query id
  → local matches (curated items + app index)
  → file provider (if enabled/available)
  → rank + group + cap
  → results event (stale queries cancelled)
  → UI list
```

- 新查询取消旧请求；结果带 `queryId`，前端丢弃过期结果。
- 本地条目/应用同步/极快；文件 provider 异步。
- 空查询显示按主环顺序排列的六个分类。方向键、Tab 和 Shift+Tab 循环选择，Enter 或单击进入。文字输入焦点保留，输入数字和输入法组合不触发分类。
- 输入法组合期间不查询、不执行；`compositionend` 后再走防抖。

---

## 3. 应用索引

### 3.1 范围

| 来源 | 说明 |
|---|---|
| 用户开始菜单 | `%APPDATA%\Microsoft\Windows\Start Menu\Programs` 下的 `.lnk` |
| 全局开始菜单 | `%ProgramData%\Microsoft\Windows\Start Menu\Programs` 下的 `.lnk` |
| UWP | `shell:AppsFolder` / AUMID |
| App Paths | `HKLM/HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths` |

- Steam/Epic 库 v0.2。
- 只索引可启动目标；解析失败或目标不在本地磁盘的快捷方式跳过。

### 3.2 刷新

- 启动全量扫。
- `notify` 监听两个开始菜单目录，2s 防抖增量重扫。
- UWP/App Paths 启动扫 + 设置页“刷新应用索引”。
- 索引只在内存；不写数据库。
- 图标懒加载；不阻塞搜索首屏。

### 3.3 去重与过滤

- 按解析后的目标路径/AUMID 去重；用户开始菜单优先于全局。
- 名称含 `uninstall` / `卸载` 默认不进索引（设置可关）。
- 同一应用多语言/多快捷方式：保留一个，其余作为别名/关键词（可选）。
- 不索引帮助/readme 快捷方式（按目标/名称启发式，失败则保留）。

### 3.4 策展 vs 索引

应用程序设置页按索引顺序去重后再按名称排序，可按名称或启动目标筛选。选择时创建带新 UUID 的草稿，保留原始快捷方式或 EXE 路径。商店应用单独保存 AUMID。选择本身不启动应用，只有保存才写入配置。

- Applications 分类里的 item 是**策展**；索引是搜索用的全量应用。
- 搜索时策展项优先；索引项不写进配置，除非用户在设置页导入（`origin: imported`）。
- 结果项标记 `kind`（app/file/folder/url/web/command）、`source`（curated/indexed/file/web）和 `provider`。

---

## 4. 文件 provider

### 4.1 优先级（固定）

```text
Everything → Listary → Explorer
```

- 用户只能启用/禁用，不能拖拽排序；没有 `provider` 手选项。
- 同一时间一个活动 provider；不合并结果。
- 文件结果带 provider 徽标。
- Explorer 是显式动作，不是结果源。

### 4.2 Everything

- v1 **只走 IPC**（`WM_COPYDATA` 打到 Everything 的隐藏窗口）；不做 HTTP Server 兜底。
- 引导：安装 Everything Service，Everything 以普通权限运行。管理员运行时 IPC 会被 UIPI 挡掉；设置页提示“Service + 非提权”，**不引导开 HTTP**。
- 不自动启动 Everything。设置提供官网入口与连接测试。
- 查询：文件名/路径匹配；返回路径、是否文件夹、大小/修改时间（可选）。
- 每次文件查询前实时探测（`FindWindow` 隐藏窗口），带短缓存与退避。

### 4.3 Listary 7

- 本地 HTTP API，默认端口 `38431`；**必须由用户手动开启**。
- 设置页提供端口字段和开启说明；Test 按钮验证。
- API 能力以实际安装版本为准；如果返回不足/不稳定，降级 Everything/Explorer。
- 不自动启动 Listary。

### 4.4 Explorer 兜底

- 没有 provider 时，Files 组显示“安装 Everything 获得即时文件搜索”+ 官方链接；已安装任意一个则不提示。
- “用 Explorer 搜索”动作：
  `search-ms:query=<q>&crumb=location:shell%3A%2F%2FMyComputer`
  打开“此电脑”搜索。1b 探针仅在系统返回路径不存在（Win32 3）时按 [Shell 的位置语法](https://learn.microsoft.com/en-us/windows/win32/shell/search-protocol-crumb)用 `crumb=location:shell%3AMyComputerFolder` 重试一次，查询词和范围不变。再次失败则报告错误，不移除范围或自动启动其他程序。
- Explorer 结果不内联显示；是显式动作，不是异步结果源。

### 4.5 Windows Search

- **v1 不实现** SystemIndex/OLE DB。
- v0.2 如需：优先 C# sidecar，避免 Rust COM/OLE DB 的复杂度。

---

## 5. 结果与排序

### 5.1 分组

固定顺序：**Apps → Files → Websites → Web**；空组隐藏。

| 组 | 来源 | 上限 |
|---|---|---|
| Apps | 策展应用 + 应用索引 | 8 |
| Files | 活动 provider | 8 |
| Websites | 策展网页 | 4 |
| Web | URL / 搜索引擎 | 1 |

### 5.2 评分

- 排序键（总序）：组序 → matchTier（exact / prefix / word-prefix / fuzzy）→ curated > indexed → 名称长度。
- 策展项与索引项按解析目标/AUMID 去重（策展胜）；文件结果按完整路径去重。
- 文件结果按 provider 返回顺序/名称匹配；不做跨 provider 归一化。
- 大小写不敏感；中文按原字符匹配；拼音**首字母**作为最低匹配层进 v0.1，全拼 v0.2。
- 不把搜索结果硬塞进星环；一律列表浮层。

### 5.3 结果项

```text
[icon]  Title
        subtitle (path / URL / source)
        [provider badge] [admin shield]
```

- 图标懒加载；缺图占位。
- 路径过长中间省略；tooltip 显示完整路径。
- 文件/文件夹显示 provider 徽标；应用显示 `curated`/`indexed` 可选。

---

## 6. 动作

| 动作 | 行为 |
|---|---|
| `Enter` / 单击 | 打开 |
| `Shift+Enter` | 打开所在文件夹（文件/文件夹/应用） |
| `Ctrl+Enter` | 管理员启动（应用/终端） |
| `Ctrl+Shift+C` | 复制路径/URL（`Ctrl+C` 保留输入框原生复制） |
| 右键 | 行内菜单提供打开、所在文件夹、复制路径和管理员启动，按目标隐藏不可用动作 |
| `Esc` | 清空；空查询回主环 |

- 不提供 pin/最近使用（v1）。
- 打开失败：toast + 日志；不关闭搜索（除非启动成功）。
- 管理员启动失败：toast，保留结果。

---

## 7. Web 行

- 查询是 URL → “打开 <url>”。
- 否则 → “用 <engine> 搜索 …”。
- 默认 Bing；可换 Google / DuckDuckGo / Baidu。
- 默认浏览器打开。
- **只有用户选择 Web 行才联网**；输入/停留不发起网络请求。

---

## 8. Provider 状态与引导

设置页 Search：

| 状态 | 含义 | 引导 |
|---|---|---|
| Connected | 可用 | 显示 Test/端口 |
| Not running | 已安装未运行 | 手动运行后重试连接 |
| API disabled | Listary HTTP 未开 | 开启说明 + 端口 |
| IPC denied | Everything 权限受限 | 提示“安装 Service + 非提权运行”，不引导开 HTTP |
| Not installed | 未安装 | 官方下载链接 |
| Error | 其他 | 错误码 + 日志 |

- 状态在每次文件查询时实时探测（正缓存 30s / 负缓存 5s，连续失败退避 30s）；启动、设置页打开、Test 时强制刷新。
- 无 provider 时 Files 组提示；已安装任意一个则不提示。
- 不自动启动第三方应用。

---

## 9. 隐私与安全

- 本地搜索不联网；不把 query 发给搜索引擎，除非用户选 Web 行。
- 不记录搜索历史（v1）；日志不记录 query 全文（debug 可选脱敏）。
- Provider 是本机进程/端口；只读结果，不写对方配置。
- 不自动启动第三方；不修改 Everything/Listary 设置。
- Explorer 兜底是系统搜索，可能联网（Windows 行为）；提示语说明“Explorer 搜索，可能较慢”。

---

## 10. 性能与取消

- 本地 120ms 防抖；文件 250ms。
- 每次查询带 `queryId`；新查询取消旧请求。
- 文件 provider 超时（例如 1.5s）返回部分/空，不阻塞 UI。
- Provider 探测：Everything `FindWindow`（<1ms）；Listary TCP connect 100ms；正缓存 30s / 负缓存 5s；连续失败退避 30s。
- 结果上限 8/8/4/1；列表虚拟化只在需要时加。
- 图标懒加载；provider 状态缓存；索引只在内存。
- 目标：应用搜索 <30ms；Everything 热首屏 <300ms。

---

## 11. 失效模式

| 情况 | 行为 |
|---|---|
| Everything 未运行 | 状态 Not running；降级 Listary/Explorer |
| Everything IPC denied | 状态 IPC denied；提示装 Service + 非提权；降级 Listary/Explorer |
| Listary API 未开 | 状态 API disabled；提示开启 |
| 两个都没装 | Files 组提示 + 下载链接；Explorer 动作 |
| Provider 超时 | 返回空/部分；toast 可选；不阻塞 |
| 索引扫描失败 | 保留旧索引；日志；设置页可重试 |
| 快捷方式损坏 | 跳过；debug 日志；不影响其他项 |
| 图标失败 | 占位；不阻塞 |

---

## 12. 测试样本

- 应用：开始菜单 lnk、UWP（计算器/设置）、App Paths（如 `code`）。
- 文件：中文名、空格、长路径、隐藏文件、网络盘、OneDrive 占位文件。
- Provider：Everything 运行/未运行/管理员；Listary API 开/关；都没有。
- 查询：空、单字符、中文、URL、超长、特殊字符、IME 组合。
- 动作：打开、所在文件夹、复制、管理员、失败目标。

---

## 13. v0.2

- Windows Search sidecar；
- recents / 搜索历史 / pin；
- 搜索前缀/scope；
- Steam/Epic；
- 多 provider 合并/去重；
- 全拼（首字母已在 v0.1）；
- Everything HTTP 兜底（仅当 IPC 不可用且能安全绑定时评估）；
- 文件预览。
