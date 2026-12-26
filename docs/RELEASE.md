# 发布

> 决策：[`../DECISIONS.md`](../DECISIONS.md) · 测试：[`TESTING.md`](TESTING.md)

---

## 1. 版本

- SemVer：`MAJOR.MINOR.PATCH`。
- **v1 ≡ v0.1.0**（首个公开发布）；文档里的“v1 范围”指 v0.1.0。
- v0.x 允许 breaking change；每次 breaking 在 CHANGELOG 标注。
- `CHANGELOG.md` 用 Keep a Changelog；`Unreleased` → 版本日期。
- 预览版 `v0.2.0-alpha` 已发布，当前本地候选为 `v0.3.0-alpha`。预览编号独立于首版功能范围，未开放后续路线图功能。后续版本在维护者 PR 合并并核对 CI 后，在对应的合并提交上创建新标签。手动创建 GitHub Release，勾选 Pre-release，上传同一构建的安装包、便携包和 SHA256SUMS.txt。

---

## 2. 产物

| 产物 | 说明 |
|---|---|
| `OrbitHub_<version>_x64-setup.exe` | NSIS 每用户安装，不弹 UAC |
| `OrbitHub_<version>_x64-portable.zip` | 便携；`portable.txt` 检测后写 `.\data` |
| `SHA256SUMS.txt` | 所有产物校验和 |
| `CHANGELOG` 片段 | release notes |

- 默认安装到 `%LOCALAPPDATA%\Programs\OrbitHub`。从 v0.3.0-alpha 起可浏览或输入当前用户可写的专用目录。安装器拒绝便携目录，新装时遇到同名程序、卸载器或 LICENSE 会提示另选目录。
- 升级从当前用户的 InstallLocation 读取原路径。要换目录，请先退出环聚并卸载，再选新路径安装。卸载保留配置。
- 配置：`%APPDATA%\OrbitHub`；缓存/日志：`%LOCALAPPDATA%\OrbitHub`。
- 卸载默认保留配置；文档说明手动删除路径。
- 不做 MSI（v1）。

---

## 3. 签名

- v0.1.0 **不签名**；Windows SmartScreen 可能拦截。
- README/Release 页面明确说明，并给 SHA256。
- 未来：Azure Trusted Signing / EV 证书；签名后再考虑自动更新信任链。
- 更新清单签名（minisign）与 Windows Authenticode 是两件事；v0.2 生成并保管私钥。

### 3.1 杀软误报（DI-21）

未签名 + 全局键盘钩子 + 开机自启，容易被启发式判定为键盘记录器。这比 SmartScreen 更影响首次安装：

- 不混淆、不加壳、不打包成自解压 stub；保持可复现构建。
- 发布前向 Microsoft Security Intelligence 提交误报申诉（附 SHA256、下载链接、行为说明）。
- README/Release 写明“全局钩子只用于 Win/Win+S，不记录按键”；提供“关闭 Win 接管”作为可验证的降级。
- 记录用户反馈的杀软名称/版本；必要时在 release notes 给排除说明，但不建议用户长期关闭防护。

---

## 4. 自动更新（v0.2）

- GitHub Releases，更新组件另选。
- 更新清单单独签名；私钥不入库。
- 更新前备份配置；失败回滚。
- 稳定通道 / beta 通道（可选）。
- v0.1 只提供手动下载。

---

## 5. CI 发布

[windows-build](../.github/workflows/windows-build.yml) 在 Linux 检查工作区，在 Windows 构建应用和回归探针。Phase 3D 增加 OrbitHub-packages-x64 产物，包含安装包、便携包和 SHA256SUMS.txt。工作流仍需在 GitHub 验证，不创建发布草稿。

本地完成 Release 构建后，在仓库根目录运行 python3 scripts/package-release.py，需要 Python 3.11+ 和 NSIS 3。脚本读取 Cargo.toml 中的版本号，在 `target/packages/release/v<版本号>/` 生成未签名产物。进入该目录后用 `sha256sum -c SHA256SUMS.txt` 检查。手测包单独输出到 `target/packages/smoke/`，历史构建按版本保存在 `target/packages/archive/`。CI 只上传 release 子目录内的发布产物。

卸载只移除应用文件、快捷方式、本程序的登录项和卸载项。如需清除用户数据，请退出程序，备份后手动删除上文列出的配置和缓存目录。

下列发布流程仍为目标。

```text
push/tag v*
  → GitHub Actions windows-latest
  → cargo fmt/clippy/test
  → cargo build --release (exe)
  → makensis (NSIS)
  → portable zip
  → SHA256SUMS
  → draft release (manual publish)
```

- tag 触发 draft，不自动公开。
- Release notes 从 CHANGELOG 取。
- 上传失败可重跑；不覆盖已发布版本，改为新 patch。

---

## 6. 发布前检查

- [ ] `DECISIONS.md` 范围与实现一致；
- [ ] 手测矩阵通过（`TESTING.md`）；
- [ ] 性能按口径测量并记录（软目标 + 触发线）；
- [ ] 中英文案完整；
- [ ] 安装版/便携版都能启动；
- [ ] 在 Windows 11 24H2 核对 NSIS 安装程序、安装版与便携版的 `OrbitHub.exe`、开始菜单快捷方式和托盘均显示[深蓝底三胶囊图标](assets/orbit-hub-dark.svg)。在深浅色背景及 100%、150%、200% 缩放下检查透明边缘和中心线条；
- [ ] 卸载保留配置符合预期；
- [ ] 升级安装不丢配置；
- [ ] 日志/诊断可用；
- [ ] README/截图/CHANGELOG 更新；
- [ ] SHA256 生成；
- [ ] 无 secret/证书/个人路径入库；
- [ ] 第三方 notices 更新；
- [ ] 杀软误报申诉已提交（见 §3.1）。

---

## 7. 回滚

- 保留上一版安装包与 SHA256。
- 配置迁移前备份；新版本启动失败时用户可回退旧版。
- 若配置 schema 升级不可逆，先备份并在 release notes 说明。
- 严重问题：撤回 release（unpublish），发布 patch；不 force-push tag。

---

## 8. 发布后

- 监控 issue（无遥测，靠用户反馈）。
- 收集 Windows build/UAC/Provider 信息。
- 记录已知问题到 `docs/ROADMAP.md` / release notes。
- 不把崩溃上传/遥测偷偷加回来；需要诊断时让用户手动复制。
