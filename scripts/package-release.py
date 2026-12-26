"""Create unsigned, local x64 packages from the existing Windows release binary."""
import os
import shutil
import subprocess
import tomllib
from hashlib import sha256
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

root = Path(__file__).resolve().parents[1]
target = root / "target"
version = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]["version"]
dest = target / "packages" / "release" / f"v{version}"
stem = f"OrbitHub_{version}_x64"
setup = dest / f"{stem}-setup.exe"
portable = dest / f"{stem}-portable.zip"
exe = target / "x86_64-pc-windows-msvc/release/OrbitHub.exe"
if not exe.is_file():
    raise SystemExit("Build OrbitHub.exe first")
compiler = shutil.which("makensis")
if not compiler and os.name == "nt":
    candidate = Path(os.environ["ProgramFiles(x86)"]) / "NSIS/makensis.exe"
    if candidate.is_file():
        compiler = str(candidate)
if not compiler:
    raise SystemExit("NSIS 3 is required to package Orbit Hub")
dest.mkdir(parents=True, exist_ok=True)
flag = "/" if os.name == "nt" else "-"
subprocess.run(
    [compiler, f"{flag}V2", f"{flag}DVERSION={version}", f"{flag}DPACKAGE={setup}",
     str(root / "scripts/OrbitHub.nsi")], check=True, cwd=root,
)
with ZipFile(portable, "w", ZIP_DEFLATED) as archive:
    archive.write(exe, "OrbitHub.exe")
    archive.writestr("portable.txt", b"")
    archive.write(root / "LICENSE", "LICENSE")
with ZipFile(portable) as archive:
    if archive.testzip() or archive.read("OrbitHub.exe") != exe.read_bytes():
        raise SystemExit("Portable archive verification failed")
if setup.read_bytes()[:2] != b"MZ":
    raise SystemExit("Invalid NSIS output")
checksums = "".join(f"{sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in (setup, portable))
(dest / "SHA256SUMS.txt").write_text(checksums, encoding="ascii", newline="\n")
print(dest)
print(checksums, end="")
