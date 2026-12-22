<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/orbit-hub-dark.svg">
    <img src="docs/assets/orbit-hub-light.svg" width="80" height="80" alt="Orbit Hub">
  </picture>
</p>

# Orbit Hub · 环聚

A radial launcher for Windows 11. Press **Win** to bring up six shortcuts around your pointer. Pick a direction for something you use often, or start typing to find something by name.

[简体中文](README.zh.md) · [Documentation](docs/README.md) · [Windows builds](https://github.com/Realimote/OrbitHub/actions/workflows/windows-build.yml) · [Roadmap](docs/ROADMAP.md)

> **0.2.0-alpha** targets Windows 11 23H2 or later on x64. The development packages are unsigned. [Windows 11 24H2 acceptance testing](docs/PHASE-4A.md) is still open.

<p align="center">
  <img src="docs/assets/orbit-hub-ring.svg" width="560" alt="Six numbered shortcuts around the pointer, with Applications highlighted at the lower right">
  <br>
  <em>Main ring illustration · Press 3 to browse apps.</em>
</p>

## Try the portable build

In a successful Windows build, download and unpack the `OrbitHub-packages-x64` artifact. It contains the installer, portable ZIP and checksums.

1. Check the portable ZIP against the `SHA256SUMS.txt` from the same build. Extract it to a writable folder and keep `portable.txt` beside `OrbitHub.exe`. Settings, cache and logs stay under `data\`.
2. Run `OrbitHub.exe` as a standard user. By default Orbit Hub takes over **Win** and **Win+S**. Hold **Esc** during startup to keep the Windows shortcuts, or pause takeover from the tray.
3. Open Settings from the tray. Add a project folder under Files, then show the launcher and press **1**. Select the folder and press **Enter** to open it.

For a per-user installation, exit Orbit Hub and run the matching `x64-setup.exe` installer. The installed app keeps its configuration in `%APPDATA%\OrbitHub`. See [packaging and upgrades](docs/RELEASE.md).

## Find your way around

| To | Use |
| --- | --- |
| Show the ring | **Win**, **Alt+Space** if available, or **Show launcher** in the tray |
| Browse shortcuts | **1** Files · **2** Websites · **3** Applications · **4** Terminal |
| Search | **5**, **Win+S**, or type on the main ring |
| Open Windows or Orbit Hub settings | **6**, then choose one of the two entries |
| Select and open | Arrow keys and **Enter**, or click a target |
| Go back or close | **Esc** |

Use **Settings → Websites → Add from browser bookmarks (except Firefox)** to filter local Edge, Chrome, Brave and Vivaldi bookmarks. For Firefox, export your bookmarks to HTML, then choose **Add from Firefox bookmarks HTML** on the same page and open `bookmarks.html`. Select a site, review its name and URL, then save it to the ring.

The second ring replaces the first in the same spot. You can rename shortcuts, change icons and reorder items in Settings. Appearance options include light and dark modes, a wallpaper accent and reduced motion. Screen reader compatibility is not guaranteed in v0.1.0.

## What happens to a search?

Applications and saved sites are searched locally. File results come from a running Everything instance over IPC or from Listary’s local API. If neither is available, you can open a search in File Explorer. Orbit Hub never starts either service for you.

The Web row opens your browser only when you select and activate it. If it is the only result, press **↓** first, then **Enter**. Website icons can be downloaded when you add or refresh a site. You can disable these downloads in Settings. There is no telemetry or crash reporting service.

## Build on Linux

Orbit Hub runs as one Rust process with a GPUI interface. Set up [Rust, cargo-xwin and the packaging tools](docs/DEVELOPMENT.md#7-环境与工具), then run these commands from the repository root.

```bash
cargo test --locked --workspace
python3 scripts/build-linux.py
python3 scripts/package-release.py
```

The last step requires Python 3.11+ and NSIS 3. It writes the installer, portable ZIP and checksums to `target/`. Verify hotkeys, focus and multi-monitor behavior on [Windows hardware](docs/TESTING.md#5-windows-手测矩阵).

[Architecture](docs/ARCHITECTURE.md) · [Configuration](docs/DATA-MODEL.md) · [Search](docs/SEARCH.md) · [Security reports](SECURITY.md)

## Project

[MIT licensed](LICENSE). Issues and design feedback are welcome. [External pull requests](CONTRIBUTING.md) are closed until v0.1.0.

The ring was inspired by the Orbit Launcher in [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri). Orbit Hub is an independent Windows project.
