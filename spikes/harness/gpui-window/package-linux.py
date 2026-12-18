"""Collect the two Linux-built probes for the 24H2 window/provider round."""
import hashlib
import os
from pathlib import Path
import zipfile

HERE = Path(__file__).resolve().parent
WORKSPACE = HERE.parents[1]
OUT = WORKSPACE / "target"
TARGET = Path(os.environ.get("CARGO_TARGET_DIR", WORKSPACE.parent / "target"))
BIN = TARGET / "x86_64-pc-windows-msvc/release"
ARCHIVE = OUT / "OrbitHub-24H2-explorer-x64.zip"


def sha(data):
    return hashlib.sha256(data).hexdigest()


def script(exe, digest, args, log):
    # Only fixed inputs. No path, query or command from the user is interpolated.
    text = f"""@echo off
setlocal
pushd "%~dp0" || exit /b 1
echo Log: {log}
echo For GPUI tests use tray Quit to finish. See START-HERE.txt.
>>"{log}" echo build={digest}
.\\{exe} {args} >>"{log}" 2>&1
if errorlevel 1 echo Check {log} for errors.
findstr /C:"summary " /C:"settings:" /C:"explorer " /C:"provider=" /C:"selected=" /C:"icon" /C:"IShellItemImageFactory" /C:"game_active=" /C:"game_handoff=" /C:"alt_space=" /C:"focused=false" /C:"startup takeover=" /C:"return=skipped" /C:"session=" /C:"clean exit" "{log}"
popd
pause
"""
    return text.replace("\n", "\r\n").encode("ascii")


def package():
    gpui, provider = "gpui-window.exe", "provider-icon.exe"
    files = {name: (BIN / name).read_bytes() for name in (gpui, provider)}
    files["README.md"] = (HERE / "README.md").read_bytes()
    files["provider-icon.md"] = (HERE.parent / "provider-icon/README.md").read_bytes()
    guide = (HERE / "WINDOW-PROVIDER.md").read_text(encoding="utf-8")
    files["START-HERE.txt"] = guide.replace("\n", "\r\n").encode("utf-8-sig")
    icons = (r'"%SystemRoot%\explorer.exe" "%SystemRoot%" '
             r'"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App" '
             r'".\missing-sample.txt"')
    for number, (name, exe, args) in enumerate([
        ("window", gpui, ""),
        ("settings", gpui, "--settings"),
        ("everything", provider, "--everything <nul"),
        ("icons", provider, icons),
        ("game", gpui, "--game-mode"),
        ("recovery", gpui, ""),
        ("focus", gpui, ""),
        ("explorer", provider, "--explorer"),
    ], 1):
        filename = f"{number}-{name}.cmd"
        if filename not in guide:
            raise ValueError(f"Missing checklist for {filename}")
        files[filename] = script(exe, sha(files[exe]), args, f"{name}.log")
    files["SHA256SUMS.txt"] = "".join(
        f"{sha(data)}  {name}\r\n" for name, data in files.items()
    ).encode("ascii")
    OUT.mkdir(exist_ok=True)
    with zipfile.ZipFile(ARCHIVE, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(name, data)
    with zipfile.ZipFile(ARCHIVE) as archive:
        for name, data in files.items():
            if archive.read(name) != data:
                raise ValueError(name)
    print(sha(ARCHIVE.read_bytes()), ARCHIVE)


if __name__ == "__main__":
    package()
