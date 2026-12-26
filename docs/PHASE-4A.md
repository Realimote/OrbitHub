# Phase 4A · Windows 11 产品验收

2026-12-22 开始。Phase 3D 主体合并于 `be497e1`，`ec32e55` 完成开发交接。以下构建只用于验收，合并前核对维护者 PR 的 Windows CI。不同 SHA256 的样本分开记录。

## v0.3.0-alpha 配色与轨道复测候选（2026-12-26）

本地 Linux 交叉编译，NSIS 3.11，未签名。执行[配色与轨道复测](PHASE-3D-SMOKE.md#配色与轨道复测2026-12-2624h2-待验)及下方同一程序的完整矩阵。Windows CI、24H2 真机和性能采样仍待完成。

- **4A / 4B**　[日志汇总](TESTING.md#61-本地日志汇总)分开统计 Win、Win+S、系统放行和抑制，报告首帧样本差与退出汇总是否存在。测试使用合成日志。安装包 5,656,996 字节，低于 30 MB 软目标。
- **4C**　宣纸、青瓷和玄墨配色及轨道动效已接入。测试覆盖固定预设实色底的文字与标记对比度、短弧跨界与折返、指向线进度和空搜索退出首帧。半透明合成后的可读性、热区与 60 fps 仍需实机验证。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `3490d92bf3b504a93d83d3a035ed50c69db7bdfbad3b9d45652da2f64cb3c17c` |
| OrbitHub_0.3.0-alpha_x64-setup.exe | `bcc65fa736fc22763347978be10ad859afdd0b17523629a5c5001aeeb1f07249` |
| OrbitHub_0.3.0-alpha_x64-portable.zip | `b262968fb2320d986dc4b1b80b180020fdc760383a088d410d68dc8e041c951f` |
| OrbitHub_Phase4A_x64-smoke.zip | `ee8ce0691bb950e482f284ce8442bbdbcda033fe8d45578edf2820bf63879f3b` |

<details>
<summary>本轮验证命令（387 项 Rust、6 项 Python 测试及以下检查均通过）</summary>

GPUI 0.2.2 与 proc-macro-error2 的上游兼容性提示仍在。三个包解出的程序与构建输出逐字节一致。手测包内文件均通过校验。

```bash
set -eo pipefail
cargo fmt --all -- --check
cargo test --locked --workspace
python3 -B -m unittest discover -s scripts
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-release.py
python3 scripts/package-smoke.py
dir=target/packages/release/v0.3.0-alpha
exe=target/x86_64-pc-windows-msvc/release/OrbitHub.exe
smoke=target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip
(cd "$dir" && sha256sum -c SHA256SUMS.txt)
7z t "$dir/OrbitHub_0.3.0-alpha_x64-setup.exe"
7z x -so "$dir/OrbitHub_0.3.0-alpha_x64-setup.exe" OrbitHub.exe | cmp - "$exe"
unzip -p "$dir/OrbitHub_0.3.0-alpha_x64-portable.zip" OrbitHub.exe | cmp - "$exe"
unzip -t "$smoke"
unzip -p "$smoke" OrbitHub.exe | cmp - "$exe"
check=$(mktemp -d)
unzip -oq "$smoke" -d "$check"
(cd "$check" && sha256sum -c SHA256SUMS.txt)
sha256sum "$exe" "$dir/"*exe "$dir/"*zip "$smoke"
stat -c '%s %n' "$dir/"*exe
git diff --check
```

</details>

## v0.3.0-alpha 编辑模式置顶复测候选（2026-12-26）

本轮在上一候选基础上加入外观开关，仅更新本地 Windows x64 手测包。按[编辑模式置顶清单](PHASE-3D-SMOKE.md#编辑模式置顶复测2026-12-2624h2-待验)验证遮挡、托盘找回、切换层级、普通星环恢复和跨屏拖动。24H2 真机结果及性能数据待记录。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `78d4e862f56972ed863d39b7f48c089a251e9422d88c2f66cd2ea2b3b2b309b4` |
| OrbitHub_Phase4A_x64-smoke.zip | `a165f920793fd116bce6f425c7f66019dc5a952fe0d70cb32e29c59d9d9adf11` |

执行下方窗口与批量添加候选的同一组验证命令。381 项 Rust 测试、3 项 Python 测试、格式、两端 Clippy、交叉编译和打包校验通过。配置测试覆盖旧配置默认置顶、开关双向保存、重启读取和未知字段保留。GPUI 和 proc-macro-error2 的上游兼容性提示仍在。

## v0.3.0-alpha 窗口与批量添加复测候选（2026-12-26）

维护者完成上一轮验证后反馈窗外点击无退场、越界拖动消失、编辑中操作其他应用卡顿，以及导入只能单选和重复添加。本轮保留原版本号，仅更新本地 x64 手测包。请用[窗口与批量添加清单](PHASE-3D-SMOKE.md#窗口与批量添加复测2026-12-2624h2-待验)对照测试。Windows 11 24H2 上的动画连续性、跨屏合成、焦点、文件夹对话框和性能采样仍待验证。之前的安装版、发布便携包和测量结果均属于旧构建。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `e4509e9026fb234dc783a618b4df2720a034a06f804f385b6589e84f663f0565` |
| OrbitHub_Phase4A_x64-smoke.zip | `6d979450bf6f1861cc8d3a4f40b65a04ac71bc4d09812c0c7846abd8798d9bb3` |

Linux 上 380 项 Rust 测试和 3 项 Python 测试通过。以下检查全部通过，GPUI 和 proc-macro-error2 的上游兼容性提示仍在。另核对了包内所有 SHA256 及随包清单。

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 -B -m unittest discover -s scripts
python3 scripts/build-linux.py
python3 scripts/package-smoke.py
unzip -t target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip
unzip -p target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip OrbitHub.exe | cmp - target/x86_64-pc-windows-msvc/release/OrbitHub.exe
git diff --check
```

## v0.3.0-alpha 编辑与搜索复测候选（2026-12-26）

维护者已完成上一轮验证并反馈八项交互问题。原构建校验值及完整实测数据未随反馈提供。本轮沿用预览版号，按下表的程序 SHA256 单独记录。先按[新增清单](PHASE-3D-SMOKE.md#编辑与搜索复测2026-12-2624h2-待验)复核，再覆盖同构建窗口、热键、恢复、交付和性能矩阵。

- 4A / 4C 已调整设置框进出和切换、同行与跨行键盘导航、每个入口的焦点记忆、完成编辑后原位浏览、副环返回热区、越界拖动、搜索和托盘宽度。普通模式窗外点击需在先切走再完成编辑的路径上专门复测。
- 4B 增加真实文件行首次绘制采样和[本地日志汇总](TESTING.md#61-本地日志汇总)。本候选 NSIS 安装包为 5,636,521 字节，低于 30 MB 软目标。冷启动、获焦与归还、首帧 p50/p95、工作集、热查询和动效帧率待 Windows 实测。
- 4D 已保护搜索菜单过期操作和留白点击。跨屏拖动的捕获、透明图像合成与清理、系统恢复和安装升级均待 24H2 实测。当前本地修改尚无对应的 Windows CI 构建。

Linux 上 373 项 Rust 测试、3 项 Python 测试、格式、两端 Clippy 和 x64 交叉编译通过。GPUI 和 proc-macro-error2 的上游兼容性提示仍在。NSIS 3.11，未签名。三个包内的程序均与构建输出逐字节相同，状态图通过 Archify showcase，在两种视口下检查了明暗主题。gpui-window 与 provider-icon 两个回归探针分别交叉编译通过，结果与产品实测分开记录。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `9a94d6e77f8c3d7d05e6036429d232b0094950806d5bc85dbeec66a24d77ab13` |
| OrbitHub_0.3.0-alpha_x64-setup.exe | `d51a67d7118e6120592faea24767b43addd1fd249b04005216337d411e19b849` |
| OrbitHub_0.3.0-alpha_x64-portable.zip | `be8ba04dd0e598f29212f911723418bda6b3edb85ec3489b3397d29a51505d01` |
| OrbitHub_Phase4A_x64-smoke.zip | `14088fdc7bf1be400454ee309ba34da03800ea645b8b82926e5566c5ddc08262` |

<details>
<summary>本轮本地验证命令与结果（均通过）</summary>

在仓库根目录使用[开发环境](DEVELOPMENT.md#8-验证命令)和 NSIS 3.11。Archify 的路径设置见[图源说明](diagrams/README.md)。

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 -B -m unittest discover -s scripts
python3 scripts/build-linux.py
python3 spikes/harness/gpui-window/build-linux.py
cargo xwin build --release --target x86_64-pc-windows-msvc -p provider-icon
python3 scripts/package-release.py
python3 scripts/package-smoke.py
dir=target/packages/release/v0.3.0-alpha
exe=target/x86_64-pc-windows-msvc/release/OrbitHub.exe
(cd "$dir" && sha256sum -c SHA256SUMS.txt)
7z t "$dir/OrbitHub_0.3.0-alpha_x64-setup.exe"
7z x -so "$dir/OrbitHub_0.3.0-alpha_x64-setup.exe" OrbitHub.exe | cmp - "$exe"
unzip -p "$dir/OrbitHub_0.3.0-alpha_x64-portable.zip" OrbitHub.exe | cmp - "$exe"
unzip -t target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip
unzip -p target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip OrbitHub.exe | cmp - "$exe"
sha256sum "$exe" "$dir/"*exe "$dir/"*zip target/packages/smoke/*zip
stat -c '%s %n' "$dir/"*exe
git diff --check
node "$ARCHIFY" finalize lifecycle docs/diagrams/orbit-hub-state.lifecycle.json docs/diagrams/orbit-hub-state.html --quality showcase --json
node "$ARCHIFY" visual-check docs/diagrams/orbit-hub-state.html --out-dir /tmp/orbit-1226/visual --summary
```

</details>

## v0.3.0-alpha 键鼠冲突复测候选（2026-12-25）

保持 Phase 4A。按[键鼠冲突清单](PHASE-3D-SMOKE.md#键鼠冲突复测2026-12-2524h2-待验)复核空白点击、排序失败重试、冲突选择、双击与拖动、混合输入、列表焦点、空搜索导航和全局热键。旧配置保留与本地操作冲突的组合并跳过注册。24H2 真机操作、性能与 Windows CI 仍待验证。

Linux 上 367 项测试、格式、两端 Clippy、交叉编译和打包通过。验证命令与下方编辑模式候选一致。NSIS 3.11，未签名。安装包、便携包及手测包内的程序均与构建输出逐字节一致。GPUI 和 proc-macro-error2 的上游兼容性提示仍在。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `6309165fd7efd0507da19af02d9ce6485e8a5c1a9943e64c5fbefb5ce635b196` |
| OrbitHub_0.3.0-alpha_x64-setup.exe | `4ec613898270c65fe4c6d1158e18a15be640c55a6e4f3b0cc5078c7fcbe9e1fd` |
| OrbitHub_0.3.0-alpha_x64-portable.zip | `553d8ec759b9036dcc844d0177d3bb4ffdce4415f1e52500546ee64c46735400` |
| OrbitHub_Phase4A_x64-smoke.zip | `9982ed50fbd00ab52f80fb188bb8196ee16acab5f6a92c0b69d69ceba94908c3` |

## v0.3.0-alpha 编辑模式复测候选（2026-12-25）

保留 Phase 4A 和预览版号。按[编辑模式清单](PHASE-3D-SMOKE.md)复测固定圆心、右侧首次预览、带图标的设置胶囊、拖动边界、方向键分区、主环 Esc 与设置块焦点。24H2 真机、性能采样和 Windows CI 仍待验证。

Linux 上 363 项测试、格式、两端 Clippy、交叉编译和打包通过。NSIS 3.11，未签名。三个包内的程序与构建输出逐字节一致。GPUI 和 proc-macro-error2 仍有上游兼容性提示。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `47e5407b3c75fedf6d10d21447c2d42eb2b134c70186ce563af7805c5c0e7ee1` |
| OrbitHub_0.3.0-alpha_x64-setup.exe | `c28ef7410a8f5cc116cd72a127f189b8e98518a61d12d3432edcfc2969cde1a5` |
| OrbitHub_0.3.0-alpha_x64-portable.zip | `b9a0a20ee8241f8c06270c8f23097c18d8a02c23156b83f9880f7f159601b49c` |
| OrbitHub_Phase4A_x64-smoke.zip | `d3f48a945172c1a2dd4096bfc1cc01aff61eead7caa9c9daf767e1a154943750` |

<details>
<summary>本轮本地验证命令（全部通过）</summary>

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-smoke.py
python3 scripts/package-release.py
dir=target/packages/release/v0.3.0-alpha
exe=target/x86_64-pc-windows-msvc/release/OrbitHub.exe
(cd "$dir" && sha256sum -c SHA256SUMS.txt)
7z t "$dir/OrbitHub_0.3.0-alpha_x64-setup.exe"
7z x -so "$dir/OrbitHub_0.3.0-alpha_x64-setup.exe" OrbitHub.exe | cmp - "$exe"
unzip -p "$dir/OrbitHub_0.3.0-alpha_x64-portable.zip" OrbitHub.exe | cmp - "$exe"
unzip -t target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip
unzip -p target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip OrbitHub.exe | cmp - "$exe"
git diff --check
```

</details>

## v0.3.0-alpha 本地候选（2026-12-24）

Linux 交叉编译，NSIS 3.11，未签名。356 项测试、格式及两端 Clippy 通过。打包命令见[开发文档](DEVELOPMENT.md#8-验证命令)。[目录选择、升级和卸载](PHASE-3D-SMOKE.md#安装升级与卸载)及其余 Windows 11 24H2 原生行为、性能和 CI 待测。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `48a65e57f30ffffa3d52934c47fa5d6442692bd1cc8872c11e81cfddeb019da7` |
| OrbitHub_0.3.0-alpha_x64-setup.exe | `d165f1cbb62e28f978595d8196bf828d44469635d801f5a362a9fdd434e372e6` |
| OrbitHub_0.3.0-alpha_x64-portable.zip | `d05d6583338e13b35ebaf72e6f4267b2b2dff5736b3dbdba675e2a21adcfbd97` |

## Phase 4A 开发手测包

`v0.2.0-alpha` 已发布。此后的编辑模式改动使用 `python3 scripts/package-smoke.py` 单独打包。本轮输出为 `target/packages/smoke/OrbitHub_Phase4A_x64-smoke.zip`，解压后运行 `2-settings.cmd`。按包内 `START-HERE.txt` 验收，记录 `OrbitHub.exe` 的 SHA256。手测包重复生成会更新，已发布版本的校验值仅适用于原构建。

历史产物按版本归档在 `target/packages/archive/v<版本号>/`。下方验证命令保留当时路径，当前打包路径见[开发文档](DEVELOPMENT.md#8-验证命令)。

## v0.2.0-alpha 已发布预览版

Phase 3D 功能开发已结束，当前为 Phase 4A。复测已发布版本时使用该版便携包和[手测清单](PHASE-3D-SMOKE.md)，先验证两个书签入口、托盘尺寸与圆角、玻璃控件，再完成下方完整矩阵。GitHub CI、24H2 实测和性能采样均待完成。

本地 Linux 交叉编译的 Windows x64 未签名版本通过 347 项测试、格式检查和两端 Clippy。NSIS 3.11 安装包与便携包均通过校验，解包后程序与构建输出逐字节相同。GPUI 和 proc-macro-error2 仍有上游兼容性提示。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `1e53560431cd6d1eb2ef406cb54cd3c103ade3afbabb1851ebfad5de607c2cc0` |
| OrbitHub_0.2.0-alpha_x64-setup.exe | `d9069a6ce9562d78ae7ad26de8279a5b6d6d89634d72fa9c64a5606571a60ca5` |
| OrbitHub_0.2.0-alpha_x64-portable.zip | `a5f338de629c30ef090e82c626567d77d31c29dce74bd7caf02960a93c854997` |

<details>
<summary>v0.2.0-alpha 本地验证命令（全部通过）</summary>

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-smoke.py
python3 scripts/package-release.py
(cd target && sha256sum -c SHA256SUMS.txt)
7z t target/OrbitHub_0.2.0-alpha_x64-setup.exe
7z x -so target/OrbitHub_0.2.0-alpha_x64-setup.exe OrbitHub.exe | cmp - target/x86_64-pc-windows-msvc/release/OrbitHub.exe
git diff --check
```

</details>

## 早期开发构建（已清理，保留历史校验值）

| 项目 | 记录 |
|---|---|
| 构建 | Linux 交叉编译，Windows x64 Release，未签名 |
| OrbitHub.exe SHA256 | `18aef9eb72ae1de1107f59a1791b8866bac5502f203b72bdf453739a77ec2f31` |
| 手测包 | `target/OrbitHub-Phase3D-x64.zip`，沿用原脚本名 |
| 手测包 SHA256 | `6bc4b636fa72ee01bab74edb00b141921304581d206ebfe053a58c10af0a5738` |
| 安装包 | NSIS 3.11，5,500,124 字节，低于 30 MB 目标 |
| 静态核对 | 手测包、便携包与安装包的程序逐字节相同，11 种图标尺寸齐全。上游 GPUI 和 proc-macro-error2 仍有未来兼容性提示 |

## 0.1.0-alpha 历史构建

Windows x64 未签名预览版。安装包和便携包中的程序与交叉编译输出逐字节一致。旧手测包已清理，本次直接使用便携包和[手测清单](PHASE-3D-SMOKE.md)。

| 文件 | SHA256 |
|---|---|
| OrbitHub.exe | `9a55262d7f86c1a85bdbb04f8fed94032abaeaa54ced122b435d7a229f373c37` |
| OrbitHub_0.1.0-alpha_x64-setup.exe | `d9f4fefe24c77a3a8aa1ca9e284c554b824bbd55471a930f2369757f038df9d8` |
| OrbitHub_0.1.0-alpha_x64-portable.zip | `472a1ec705d537f23700dc62e8d18b1ab2d002116fcbcce87a55cd6b6902ec4b` |

下列命令均通过，工作区共 341 项测试通过。

```bash
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets --all-features --locked -- -D warnings
python3 scripts/build-linux.py
python3 scripts/package-release.py
(cd target && sha256sum -c SHA256SUMS.txt)
7z t target/OrbitHub_0.1.0-alpha_x64-setup.exe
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
