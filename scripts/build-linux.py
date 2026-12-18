"""Build Orbit Hub or its GPUI probe from Linux without a Windows-hosted fxc.exe.

GPUI 0.2.2 only emits release shaders and its DPI manifest on Windows hosts.
Stage an isolated copy, embed its HLSL, and use the system D3D compiler on
startup. Keep CI on the original, precompiled Windows shader path.
"""
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-pc-windows-msvc"


def embed_shaders(gpui):
    renderer = gpui / "src/platform/windows/directx_renderer.rs"
    prefix, module = renderer.read_text().split("pub(crate) mod shader_resources {")
    shaders, suffix = module.split("mod nvidia {")
    # Use GPUI's existing blob ownership and entry-point mapping for this
    # module only. Leave debug device settings and the rest of GPUI alone.
    shaders = shaders.replace("#[cfg(debug_assertions)]", "").replace(
        "#[cfg(not(debug_assertions))]", "#[cfg(any())]"
    )
    shaders = shaders.replace(
        "D3DCOMPILE_DEBUG, D3DCOMPILE_SKIP_OPTIMIZATION, D3DCompileFromFile",
        "D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile",
    ).replace("core::{HSTRING, PCSTR}", "core::PCSTR")
    start = shaders.index("use windows::Win32::Graphics::{")
    end = shaders.index("let entry = format!", start)
    shaders = shaders[:start] + r'''
            let source = if matches!(entry, ShaderModule::EmojiRasterization) {
                include_str!("color_text_raster.hlsl")
            } else {
                include_str!("shaders.hlsl")
            };
            let source = source.replace(
                "#include \"alpha_correction.hlsl\"", include_str!("alpha_correction.hlsl")
            );
            ''' + shaders[end:]
    start = shaders.index("let shader_path =")
    end = shaders.index("if ret.is_err()", start)
    shaders = shaders[:start] + '''
            let ret = D3DCompile(
                source.as_ptr().cast(), source.len(), PCSTR::null(), None, None,
                PCSTR::from_raw(entry.as_ptr()), PCSTR::from_raw(target.as_ptr()),
                D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut compile_blob, Some(&mut error_blob),
            );
            ''' + shaders[end:]
    renderer.write_text(prefix + "pub(crate) mod shader_resources {" + shaders + "mod nvidia {" + suffix)


def build(package_name="orbit-hub"):
    metadata = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--filter-platform", TARGET
    ], cwd=ROOT))
    [gpui] = [p for p in metadata["packages"] if p["name"] == "gpui"]
    if gpui["version"] != "0.2.2":
        raise SystemExit("Review the GPUI shader build before changing versions")
    target = Path(metadata["target_directory"])
    target.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target) as tmp:
        stage = Path(tmp)
        for folder in ("src", "spikes/harness"):
            shutil.copytree(ROOT / folder, stage / folder, ignore=shutil.ignore_patterns("target"))
        shutil.copyfile(ROOT / "build.rs", stage / "build.rs")
        (stage / "docs/assets").mkdir(parents=True)
        shutil.copyfile(ROOT / "docs/assets/orbit-hub.ico", stage / "docs/assets/orbit-hub.ico")
        shutil.copyfile(ROOT / "Cargo.lock", stage / "Cargo.lock")
        manifest = (ROOT / "Cargo.toml").read_text()
        (stage / "Cargo.toml").write_text(manifest + '\n[patch.crates-io]\ngpui = { path = "gpui" }\n')
        shutil.copytree(Path(gpui["manifest_path"]).parent, stage / "gpui")
        embed_shaders(stage / "gpui")
        subprocess.run(["llvm-rc", "/FO", "gpui.res", "resources/windows/gpui.rc"],
                       cwd=stage / "gpui", check=True)
        resource = stage / "gpui/gpui.res"
        subprocess.run([
            "cargo", "xwin", "rustc", "--release", "-p", package_name,
            "--target", TARGET, "--target-dir", str(target), "--",
            "-C", f"link-arg={resource}"
        ], cwd=stage, check=True)
    if package_name == "orbit-hub":
        exe = target / TARGET / "release/OrbitHub.exe"
        out = ROOT / "target" / TARGET / "release/OrbitHub.exe"
        out.parent.mkdir(parents=True, exist_ok=True)
        if exe.resolve() != out.resolve():
            shutil.copyfile(exe, out)
        print(hashlib.sha256(out.read_bytes()).hexdigest(), out)
        return
    exe = target / TARGET / "release/gpui-window.exe"
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    archive = target / "gpui-window-x64.zip"
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as package:
        package.write(exe, "gpui-window.exe")
        package.write(ROOT / "spikes/harness/gpui-window/README.md", "README.md")
        package.writestr("SHA256SUMS.txt", f"{digest}  gpui-window.exe\r\n")
        package.writestr("run.cmd", (
            '@echo off\r\n'
            'pushd "%~dp0" || exit /b 1\r\n'
            'echo Exit using the tray Quit command. Log: gpui-window.log\r\n'
            f'>>gpui-window.log echo build={digest}\r\n'
            '.\\gpui-window.exe 2>>gpui-window.log\r\n'
            'if errorlevel 1 (echo Startup failed. Check gpui-window.log. & pause)\r\n'
            'popd\r\n'
        ))
    print(archive)
    print(exe)


if __name__ == "__main__":
    build()
