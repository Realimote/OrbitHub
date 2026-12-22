<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/orbit-hub-dark.svg">
    <img src="docs/assets/orbit-hub-light.svg" width="80" height="80" alt="Orbit Hub">
  </picture>
</p>

# Orbit Hub · 环聚

适用于 Windows 11 的星环启动器。按 **Win**，六个入口会围绕鼠标展开。常用的文件夹、网站、应用和终端，朝熟悉的方向点一下就能找到。记得名字时，直接打字搜索。

[English](README.md) · [文档索引](docs/README.md) · [Windows 构建](https://github.com/Realimote/OrbitHub/actions/workflows/windows-build.yml) · [路线图](docs/ROADMAP.md)

> **0.2.0-alpha** 面向 Windows 11 23H2 及以上版本，仅支持 x64。开发包尚未签名，[Windows 11 24H2 真机验收](docs/PHASE-4A.md)仍在进行。

<p align="center">
  <img src="docs/assets/orbit-hub-ring.svg" width="560" alt="主环的六个数字入口围绕鼠标展开，右下方的应用程序已高亮">
  <br>
  <em>主环示意图 · 按 3 浏览应用程序</em>
</p>

## 用便携版试一试

在成功的 Windows 构建页面下载并解压 `OrbitHub-packages-x64`，里面包含安装包、便携 ZIP 和校验文件。

1. 用同一构建的 `SHA256SUMS.txt` 核对便携 ZIP，解压到可写目录。让 `portable.txt` 和 `OrbitHub.exe` 留在同一目录，配置、缓存和日志会保存在旁边的 `data\` 中。
2. 以普通用户身份运行 `OrbitHub.exe`。默认接管 **Win** 和 **Win+S**。想保留系统快捷键，可以在启动时按住 **Esc**，也可以随时从托盘暂停接管。
3. 从托盘打开设置，在“文件夹”里添加一个项目目录。唤起主环，按 **1**，选中刚添加的目录，按 **Enter** 打开。

需要安装到当前用户时，先退出环聚，再运行文件名以 `x64-setup.exe` 结尾的安装包。安装版把配置保存在 `%APPDATA%\OrbitHub`。详见[安装与升级](docs/RELEASE.md)。

## 用键盘或鼠标操作

| 想做什么 | 操作 |
| --- | --- |
| 唤起主环 | 按 **Win**，或在未被占用时按 **Alt+Space**，也可从托盘选择“显示启动器” |
| 浏览常用条目 | **1** 文件夹 · **2** 网站 · **3** 应用程序 · **4** 终端 |
| 搜索 | 按 **5**、**Win+S**，或在主环直接输入 |
| 打开设置 | 按 **6**，再选 Windows 设置或环聚设置 |
| 选择并打开 | 用方向键选择后按 **Enter**，或直接单击目标 |
| 返回上一级或关闭 | 按 **Esc** |

在“设置 → 网站 → 从浏览器书签添加（除 Firefox）”中，可筛选本机 Edge、Chrome、Brave 和 Vivaldi 的书签。使用 Firefox 时，先将书签导出为 HTML，再在同一页点击“从 Firefox 书签 HTML 添加”，打开 `bookmarks.html`。选中网站后可修改名称和网址，保存才会加入星环。

进入分类后，副环在原位展开。你可以在设置里改名称、换图标、调整条目顺序，也可以切换深浅色、从壁纸取色或减少动态效果。v0.1.0 暂不保证屏幕阅读器兼容性。

## 搜索时，哪些内容会联网？

应用和收藏网站在本地匹配。文件结果优先通过 IPC 向已运行的 Everything 查询，也可使用 Listary 的本地 API。两者都不可用时，可以手动选择在资源管理器中搜索。环聚不会自动启动这两个服务。

只有选中并执行网页搜索行，才会打开浏览器。如果只剩这一行，先按 **↓** 选中，再按 **Enter**。添加网站或手动刷新时可以下载网站图标，设置里可关闭下载。环聚不收集遥测数据，也不上传崩溃报告。

## 在 Linux 上构建

环聚使用 Rust 和 GPUI，运行在单个进程中。按[开发环境说明](docs/DEVELOPMENT.md#7-环境与工具)准备 Rust、cargo-xwin 和打包工具，在仓库根目录运行以下命令。

```bash
cargo test --locked --workspace
python3 scripts/build-linux.py
python3 scripts/package-release.py
```

最后一步需要 Python 3.11+ 和 NSIS 3。安装包、便携 ZIP 和校验文件生成在 `target/` 下。快捷键、焦点和多屏行为仍需按[手测矩阵](docs/TESTING.md#5-windows-手测矩阵)在 Windows 真机上验证。

[运行时架构](docs/ARCHITECTURE.md) · [配置格式](docs/DATA-MODEL.md) · [搜索细节](docs/SEARCH.md) · [安全问题报告](SECURITY.md)

## 项目与贡献

采用 [MIT 许可证](LICENSE)。欢迎提交 Issue 和设计反馈，v0.1.0 发布前[暂不接受外部 PR](CONTRIBUTING.md)。

星环交互灵感来自 [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri) 的 Orbit Launcher。环聚是独立开发的 Windows 项目。
