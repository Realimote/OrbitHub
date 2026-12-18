"""Compatibility entry point for building the GPUI diagnostic harness."""
from pathlib import Path
import runpy

runpy.run_path(str(Path(__file__).resolve().parents[3] / "scripts/build-linux.py"))["build"]("gpui-window")
