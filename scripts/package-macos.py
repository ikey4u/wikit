#!/usr/bin/env python3
"""Compatibility entry point for packaging the GPUI desktop on macOS."""
import argparse
from importlib import import_module
from pathlib import Path
import platform
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def package(output: Path) -> Path:
    if platform.system() != "Darwin":
        raise SystemExit("Wikit.app is built on macOS")
    return import_module("package-desktop").package(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "target/wikit-macos")
    parser.add_argument("--open", action="store_true")
    args = parser.parse_args()
    app = package(args.out.resolve())
    print(app)
    if args.open:
        subprocess.run(["open", str(app)], check=True)
