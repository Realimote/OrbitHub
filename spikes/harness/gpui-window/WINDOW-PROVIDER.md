# Orbit Hub · Windows 11 24H2 x64 联合验证

解压到新的可写目录，以普通权限运行。本轮只需验证资源管理器。其余章节供补测时查阅。
每次只启动一个探针。关掉设置窗仍会驻留，换脚本前请从托盘选 Quit。日志按次追加，build= 区分各次运行。
请记下 Windows 构建号、硬件、电源模式、UAC、屏幕与缩放、服务版本，并保留录屏及操作顺序。分享前遮挡私人文件名。
新设置控件默认中文。在 cmd 中执行 set ORBIT_PROBE_LANG=en-US 后从该窗口运行脚本可看英文。

## 8-explorer.cmd → explorer.log

双击一次，脚本会请求资源管理器在“此电脑”搜索 notepad.exe。无需退出 Everything，也不用重启系统。请保留 explorer.log，并记下是否只打开一次、是否显示“此电脑”的搜索结果和正确的查询词。可以遮挡文件名后截取地址栏与搜索框。

若首个请求出现 win32=3，探针会用同一搜索范围的 MyComputerFolder 名称重试一次。dispatched=true 表示系统受理了请求，实际窗口仍以画面为准。若再次失败，请保留 stage 和错误码。

如需从设置窗口复现原来的操作，可在 Everything 已退出时运行 2-settings.cmd，点“测试 Everything”，再点“用资源管理器搜索 notepad.exe”，保留 settings.log。两条入口共用同一实现。本轮无需重测窗口、恢复或网站图标。以下是其他场景的参考步骤。

## 2-settings.cmd → settings.log

1. 启动后应直接出现普通设置窗口。缩放、最小化，从托盘“设置测试窗口”恢复，应只有一扇。关闭再从托盘打开，比较 saved_size 和 opened size。尺寸只保留到 Quit。跨屏后检查文字、滚动和按钮。
2. 打开窗口不会查询服务。Everything 普通权限运行时点“测试 Everything”预热，再点三次，每次等结果绘制完。核对已连接、文件名、条数及 everything_page_frame_us。毫秒数取微秒除以 1000，三次中位数目标低于 300 ms。elapsed_ms 是后台耗时。不要在采样时切窗。
3. 点“检查缓存”。命中时只显示状态和当时的剩余时间，过期会重新探测 Everything。点“空结果样本”，预期仍已连接且为 0 条。若实际命中，记录条数。
4. 分别在 Everything 退出、管理员权限运行、恢复普通权限后点“测试 Everything”。核对未运行、IPC 受限或实际错误、恢复连接。成功缓存 30 秒，首次失败 5 秒，连续失败 30 秒。无可用来源时可点资源管理器按钮，只有点击后才会在此电脑搜索 notepad.exe。
5. 可选。仅在需要检查本机 Listary API 时点“同时测试 Listary”，它会额外测试本机端口 38431。确认 Everything 优先，连接超时与 API 未启用分开显示。自定义端口可直接运行 provider-icon.exe --providers 端口号。
6. 点“加载图标”。依次检查 Explorer、Windows 目录、计算器 UWP、缺失文件、PowerShell 快捷方式。固定位置先显示占位，再换图标。计算器或快捷方式缺失时可回退。对照 icon_row=1 至 5。可直接运行 gpui-window.exe --settings "本地快捷方式或慢路径" 测第五格，三秒无结果保留占位。不要分享私人路径。
7. 网站图标可跳过。先点“仅查缓存”，应保留 R 且不联网。仅在同意访问 www.rust-lang.org/favicon.ico 及其 HTTPS 跳转时点“联网刷新”。成功后关闭设置窗再打开，点“仅查缓存”检查命中。断网刷新失败应回退为 R，界面仍可操作。

## 1-window.cmd → window.log

- 在编辑器中唤起。检查窗口透明、无边框、置顶、不占任务栏、无闪烁。尽量覆盖 1440p/4K、100/150/200% DPI、负坐标副屏、四角和任务栏。对照 scale、requested、actual、work。
- 分别用 Esc、裸 Win、透明角落关闭，直接打字应回原应用。透明角落点击不落到下层。点击窗口外的另一编辑器应关闭并让该处收到点击。焦点获取失败时应保持隐藏且提示。
- 鼠标打开系统开始菜单，刚打开和完全展开时分别按 Win、Win+S。与暂停接管时对照，无误唤起和失败提示。菜单关闭后两个入口恢复。另测 Win+E、Win+Tab、Win+D、Win+Shift+S、Win+L、IME、提权窗口、全屏视频、Alt+Space 冲突及托盘兜底。

## 5-game.cmd → game.log

- 默认已开启游戏模式。分别测试自动检测和托盘 Add game EXE 的无边框全屏样本。每组从游戏前台开始。
- 以 Win 或 Win+S 打开系统菜单或搜索，立即或等至少 2 秒再按 Win 或 Win+S，另试 Alt+Space。应与暂停接管时一致，无新增唤起编号或失败提示。返回游戏后立即再次试按。记录按键和画面对应时间。
- 重点核对 game_active、game_handoff、shell_foreground、start_visible、native_win_presses、alt_space 及 t_ms。保护期间 Alt+Space 应保持注销。若重新注册后很快又注销，注明当时仍在游戏还是已切到其他应用。
- 切回编辑器、窗口化、退出游戏时三个入口均应恢复。另试清空自选列表、关闭模式、手动暂停接管及按住 Win 跨越切换，确认没有误唤起、卡键或自行恢复接管。

## 3-everything.cmd → everything.log 和 4-icons.cmd → icons.log

两者均单次运行。3 仅测 Everything IPC，可在不同服务状态下重复。4 用与设置窗前四格相同的样本。交互式缓存检查可直接从 cmd 运行 provider-icon.exe --everything，回车查缓存，t 强制刷新，q 退出。

## 7-focus.cmd → focus.log

单独启动，不打开设置窗口。普通编辑器中从隐藏状态连续唤起 100 次，建议裸 Win 和 Win+S 各 50 次，看到新编号再点击环内关闭。按实际按键数检查漏触发、卡键和 Start 闪现。隐藏 5 分 10 秒后 Quit，核对 3 个工作集样本。不要拼接不同轮次。

## 6-recovery.cmd → recovery.log

检查 60 秒定时重装、锁屏解锁、睡眠恢复、切换显示器、Explorer 重启及可用的 RDP 环境。启动时按住 Esc 应跳过 Win 接管，Alt+Space 和托盘仍可用。暂停或安全模式不应因恢复事件自行解除。
先保存其他工作。异常退出测试只结束本次 gpui-window.exe，确认 Win 回系统，重开脚本后进入安全模式，托盘可手动恢复。正常 Quit 后再开不应误判。注销、关机、重启放最后，分别重开脚本检查 previous_clean 和接管状态。脚本不执行这些系统操作。
