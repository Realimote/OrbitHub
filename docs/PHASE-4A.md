# Phase 4A · Windows 11 产品验收

2026-12-22 开始。Phase 3D 主体已合并至 `be497e1`。本轮修复和托盘开关尚在本地工作区。以下构建只用于验收，合并前核对维护者 PR 的 Windows CI。不同 SHA256 的样本分开记录。

## 本地候选程序

| 项目 | 记录 |
|---|---|
| 构建 | Linux 交叉编译，Windows x64 Release，未签名 |
| OrbitHub.exe SHA256 | `18aef9eb72ae1de1107f59a1791b8866bac5502f203b72bdf453739a77ec2f31` |
| 手测包 | `target/OrbitHub-Phase3D-x64.zip`，沿用原脚本名 |
| 手测包 SHA256 | `6bc4b636fa72ee01bab74edb00b141921304581d206ebfe053a58c10af0a5738` |
| 安装包 | NSIS 3.11，5,500,124 字节，低于 30 MB 目标 |
| 静态核对 | 手测包、便携包与安装包的程序逐字节相同，11 种图标尺寸齐全。上游 GPUI 和 proc-macro-error2 仍有未来兼容性提示 |

下列命令均通过，工作区共 341 项测试通过。

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-smoke.py
python3 scripts/package-release.py
(cd target && sha256sum -c SHA256SUMS.txt)
7z t target/OrbitHub_0.1.0-dev_x64-setup.exe
git diff --check
```

## 24H2 真机记录

先退出旧版，解压到可写目录。PowerShell 运行 `Get-FileHash .\OrbitHub.exe -Algorithm SHA256` 核对本轮程序。记录 Windows 版本、CPU/GPU、电源模式、显示器和缩放、输入法、UAC、服务版本。首次运行使用独立便携目录。录屏和日志分享前遮盖私人信息。

| 顺序 | 操作与通过条件 | 结果 |
|---|---|---|
| 1 | [托盘与游戏模式](PHASE-3D-SMOKE.md#本轮修复复测)。检查勾选、双向同步、重启、失败和冲突。游戏 → 原生开始菜单或搜索 → 返回游戏全程放行，切回普通程序恢复 | 待测 |
| 2 | [窗口与热键](PHASE-2-SMOKE.md)。普通应用中连续 100 次 Win 触发获焦，单独记录主动关闭后焦点归还。点外、系统菜单放行与游戏抑制分开统计 | 待测 |
| 3 | [搜索与启动](PHASE-3D-SMOKE.md)。检查应用导入、中文输入、文件服务及降级、启动权限和图标 | 待测 |
| 4 | [主副环与取色](PHASE-3C-SMOKE.md)。对比静态壁纸和 Wallpaper Engine 预览，复核透明度、文字对比度、减少动态效果与多屏缩放 | 待测 |
| 5 | [安装和恢复](RELEASE.md#6-发布前检查)。验证便携隔离、升级、自启、卸载保留数据和安全模式 | 待测 |

按 [TESTING §6](TESTING.md#6-性能检查) 同机同版本记录三轮冷启动、热键 p50/p95、隐藏五分钟工作集和搜索延迟。玻璃开关分组记录。提交问题时写明复现步骤、预期、实际结果和证据。影响焦点、数据或恢复的阻塞问题优先修复。
