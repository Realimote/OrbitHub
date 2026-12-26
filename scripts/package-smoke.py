"""Package the current unsigned Windows acceptance build separately from releases."""
import re
from hashlib import sha256
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parents[1]
target = root / "target"
exe = (target / "x86_64-pc-windows-msvc/release/OrbitHub.exe").read_bytes()
guide = (root / "docs/PHASE-3D-SMOKE.md").read_text(encoding="utf-8")
# Keep the package and START-HERE on the same acceptance phase.
phase = re.search(r"\bPhase (\d+[A-Z]?)\b", guide.partition("\n")[0])
if not phase:
    raise SystemExit("Expected a Phase number in the smoke checklist heading")
files = {
    "OrbitHub.exe": exe,
    "portable.txt": b"",
    "START-HERE.txt": guide.replace("\n", "\r\n").encode("utf-8-sig"),
    "LICENSE": (root / "LICENSE").read_bytes(),
}
for name, args in [("1-start", ""), ("2-settings", " --settings"), ("3-liquid-glass", " --liquid-glass")]:
    cmd = f'''@echo off
setlocal
pushd "%~dp0" || exit /b 1
>>"OrbitHub.log" echo build={sha256(exe).hexdigest()}
.\\OrbitHub.exe{args} >>"OrbitHub.log" 2>&1
if errorlevel 1 echo Orbit Hub failed. Check OrbitHub.log
popd
'''
    files[name + ".cmd"] = cmd.replace("\n", "\r\n").encode("ascii")
files["SHA256SUMS.txt"] = "".join(
    f"{sha256(data).hexdigest()}  {name}\r\n" for name, data in files.items()
).encode("ascii")
dest = target / "packages" / "smoke"
dest.mkdir(parents=True, exist_ok=True)
out = dest / f"OrbitHub_Phase{phase[1]}_x64-smoke.zip"
with ZipFile(out, "w", ZIP_DEFLATED) as archive:
    for name, data in files.items():
        archive.writestr(name, data)
print(sha256(out.read_bytes()).hexdigest(), out)
