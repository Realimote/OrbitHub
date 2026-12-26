<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/orbit-hub-dark.svg">
    <img src="docs/assets/orbit-hub-light.svg" width="80" height="80" alt="Orbit Hub">
  </picture>
</p>

# Orbit Hub · 环聚

A radial launcher for Windows 11. Press **Win** to bring up six shortcuts around your pointer. Pick a direction for something you use often, or start typing to find something by name.

[简体中文](README.zh.md) · [Documentation](docs/README.md) · [Windows builds](https://github.com/Realimote/OrbitHub/actions/workflows/windows-build.yml) · [Roadmap](docs/ROADMAP.md)

> **0.3.0-alpha** targets Windows 11 23H2 or later on x64. The development packages are unsigned. [Windows 11 24H2 acceptance testing](docs/PHASE-4A.md) is still open.

<p align="center">
  <img src="docs/assets/orbit-hub-ring.svg" width="560" alt="Six numbered shortcuts around the pointer, with Applications highlighted at the lower right">
  <br>
  <em>Main ring illustration · Press 3 to browse apps.</em>
</p>

## Try the portable build

In a successful Windows build, download and unpack the `OrbitHub-packages-x64` artifact. It contains the installer, portable ZIP and checksums.

1. Check the portable ZIP against the `SHA256SUMS.txt` from the same build. Extract it to a writable folder and keep `portable.txt` beside `OrbitHub.exe`. Settings, cache and logs stay under `data\`.
2. Run `OrbitHub.exe` as a standard user. By default Orbit Hub takes over **Win** and **Win+S**. Hold **Esc** during startup to keep the Windows shortcuts, or pause takeover from the tray.
3. Open Settings from the tray. Add a project folder under Files, then choose **Done** to return to the main ring. With the default order, press **1** for Files, then the folder’s number to open it.

For a per-user installation, exit Orbit Hub and run the matching `x64-setup.exe` installer. Choose a writable folder on first install. Upgrades reuse the existing location. To move the app, uninstall and reinstall. Uninstalling preserves your settings. The installed app keeps its configuration in `%APPDATA%\OrbitHub`. See [packaging and upgrades](docs/RELEASE.md).

## Find your way around

The table shows the default order. Numbers follow visible positions, 1–6 on the main ring and up to 1–8 on a subring. Open Orbit Hub settings to edit the ring. Drag a shortcut and pause over a destination until the dashed outline moves, then release. Main ring changes save automatically. Press a number to reorder a subring, then **Esc** to save and return. On the main ring, press **Esc** again or choose **Done** to resume browsing without reopening the launcher.

To let other windows cover the editor, turn off **Settings → Appearance → Keep editor on top**. Choose **Settings** from the tray to bring the editor back. The regular ring stays on top when you finish editing.

Use **Left/Right** to move between the ring, settings capsules and panel. In the panel, move across a row with **Left/Right**, jump to either end with **Home/End**, or move between rows with **Up/Down**. **Tab** and **Shift+Tab** step through controls. Press **Enter** or **Space** to activate a button. Each capsule remembers its last focused control until you finish editing.

| To | Use |
| --- | --- |
| Show the ring | **Win**, **Alt+Space** if available, or **Show launcher** in the tray |
| Browse shortcuts | **1** Files · **2** Websites · **3** Applications · **4** Terminal |
| Search | **5**, **Win+S**, or type on the main ring |
| Open Windows or Orbit Hub settings | **6**, then choose one of the two entries |
| Select and open | Arrow keys and **Enter**, or click a target |
| Go back or close | **Esc** |

Use **Websites → Edge / Chrome bookmarks** to filter local Edge, Chrome, Brave and Vivaldi bookmarks. For Firefox, export your bookmarks to HTML, then choose **Firefox bookmarks** on the same page and open `bookmarks.html`.

For bookmarks, **Applications → Detected apps** and **Files → Add multiple folders**, click a cross to turn it into a check mark. Selections persist across filters and pages. **Save selected** adds the batch and skips duplicate targets. Select just one to edit it first. For folders, use Ctrl or Shift in the Windows dialog before checking the folders to add.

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

The last step requires Python 3.11+ and NSIS 3. It writes the installer, portable ZIP and checksums to `target/packages/release/v<version>/`. For a manual test ZIP, run `python3 scripts/package-smoke.py` and open `target/packages/smoke/`. Verify hotkeys, focus and multi-monitor behavior on [Windows hardware](docs/TESTING.md#5-windows-手测矩阵).

[Architecture](docs/ARCHITECTURE.md) · [Configuration](docs/DATA-MODEL.md) · [Search](docs/SEARCH.md) · [Security reports](SECURITY.md)

## Project

[MIT licensed](LICENSE). Issues and design feedback are welcome. [External pull requests](CONTRIBUTING.md) are closed until v0.1.0.

The ring was inspired by the Orbit Launcher in [NyxNiri](https://github.com/matsuzaka-yuki/NyxNiri). Orbit Hub is an independent Windows project.
