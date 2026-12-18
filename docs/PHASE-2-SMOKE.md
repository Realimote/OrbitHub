# Orbit Hub · Phase 2 首版手测

本次运行正式程序 OrbitHub.exe。目标环境为 Windows 11 24H2 x64 普通权限。请先从托盘退出旧探针或其他 Orbit Hub 实例。开发版默认接管裸 Win 和 Win+S。想保留这两个系统按键时，按住 Esc 启动，或从托盘选择暂停。托盘“退出”会结束进程。

## 首次启动

1. 将 ZIP 解压到新的可写目录，保留 portable.txt。双击 1-start.cmd，启动后应只显示托盘图标。命令窗口用于收集本次日志，正常退出请用托盘菜单。若不需日志可直接打开 OrbitHub.exe。
2. 托盘应有显示启动器、设置、暂停或恢复、退出四项。选择显示启动器，应在光标处出现六个胶囊，中心留空。当前是静态空壳，在窗口内单击鼠标左键关闭。尚未实现条目执行和真实搜索。
3. 回到编辑器，分别用裸 Win、Alt+Space 唤起。按 Esc 关闭并直接打字，确认焦点归还。Win+S 显示搜索占位，按 Esc 回主环，再按 Esc 关闭。点外应关闭且原应用收到点击。前台获取失败时应隐藏并提示。
4. 程序驻留时双击 OrbitHub.exe，应唤起已有实例。运行 2-settings.cmd 两次，应只有一个设置窗口。关掉设置后仍驻留。暂停接管后按 Win，系统开始菜单应打开；恢复后验证快捷键。
5. 托盘退出后，检查 data/config/config.json 和 data/config/backups/last-good.json。可在本次测试目录修改 settings.language、settings.theme.mode、categories[0].name 和 settings.takeover.winS，重启验证。语言可选 zh-CN 或 en-US，主题可选 dark 或 light。版本号和六类顺序请保持不变。设置窗当前只读。改为 winS=false 后，Win+S 应打开系统搜索，裸 Win 仍显示星环。
6. 保留 OrbitHub.log、Windows 版本、显示器缩放和录屏。日志中的 gpui-window 前缀来自复用的原生控制器。反馈前遮挡隐私，不要分享整个 data 目录。

## Phase 2 结案前补验

在新进程中连续唤起 100 次，裸 Win 和 Win+S 各 50 次，以实际触发数核对日志，不能合并不同轮次。隐藏 5 分 10 秒采集工作集。本包保留独占全屏保护。可选游戏模式和添加游戏功能暂时只在旧探针中提供。另测热键冲突、启动按住 Esc、异常退出、注销与重启、全屏与多屏。具体判据见仓库 docs/PHASE-1-CLOSEOUT.md 和 docs/TESTING.md。探针数据不能替代正式程序测量。
