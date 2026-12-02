#!/usr/bin/env python3
"""Package Wikit's GPUI desktop with its published zebkit engine; no NSH desktop runtime."""
import argparse
import json
from pathlib import Path
import platform
import plistlib
import shutil
import subprocess
import tomllib

ROOT = Path(__file__).resolve().parents[1]


def run(*args):
    subprocess.run([str(arg) for arg in args], cwd=ROOT, check=True)


def package(output: Path) -> Path:
    system = platform.system()
    if system not in ("Darwin", "Linux", "Windows"):
        raise SystemExit(f"Unsupported desktop platform: {system}")
    build = ["cargo"]
    if system == "Windows":
        # Keep the engine and dictionary code optimized. The generated GPUI
        # component code otherwise spends most of a hosted build in LLVM.
        for crate in ("gpui-kit", "wikit-desktop"):
            build.extend(["--config", f"profile.release.package.{crate}.opt-level=1",
                          "--config", f"profile.release.package.{crate}.codegen-units=64"])
    run(*build, "build", "--release", "--locked", "-p", "wikit-desktop")
    metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT))
    release = Path(metadata["target_directory"]) / "release"
    app = output / ("Wikit.app" if system == "Darwin" else "Wikit")
    if app.exists():
        shutil.rmtree(app)
    bin_dir = app / "Contents/MacOS" if system == "Darwin" else app
    bin_dir.mkdir(parents=True)
    executable = "wikit-desktop.exe" if system == "Windows" else "wikit-desktop"
    shutil.copy2(release / executable, bin_dir / executable)
    if system == "Windows":
        # zebkit-build places the Windows DLL and data beside the executable.
        for item in release.iterdir():
            if item.suffix.lower() in (".dll", ".pak", ".bin", ".dat") or item.name in ("locales", "swiftshader", "vk_swiftshader_icd.json", "zebkit-helper.exe", "LICENSES", "LICENSE", "NOTICE", "THIRD_PARTY_NOTICES", "THIRD_PARTY_NOTICES.txt", "LICENSES.chromium.html"):
                if item.is_dir():
                    shutil.copytree(item, bin_dir / item.name, symlinks=True)
                else:
                    shutil.copy2(item, bin_dir / item.name)
    elif system == "Linux":
        shutil.copytree(release / "zebkit", bin_dir / "zebkit", symlinks=True)
    if system != "Darwin":
        shutil.copy2(ROOT / "LICENSE", app / "WIKIT-LICENSE")
    if system == "Darwin":
        config = tomllib.loads((ROOT / "client/desktop/app.toml").read_text())
        desktop = tomllib.loads((ROOT / "client/desktop/Cargo.toml").read_text())["package"]
        resources = app / "Contents/Resources"
        resources.mkdir()
        shutil.copy2(ROOT / "LICENSE", resources / "WIKIT-LICENSE")
        iconset = output / "Wikit.iconset"
        iconset.mkdir(exist_ok=True)
        for pixels in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                suffix = "@2x" if scale == 2 else ""
                run("sips", "-z", pixels * scale, pixels * scale, ROOT / "client/assets/icon.png", "--out", iconset / f"icon_{pixels}x{pixels}{suffix}.png")
        run("iconutil", "-c", "icns", iconset, "-o", resources / "Wikit.icns")
        shutil.rmtree(iconset)
        with (app / "Contents/Info.plist").open("wb") as output_file:
            plistlib.dump({
                "CFBundleName": config["name"], "CFBundleDisplayName": config["name"],
                "CFBundleIdentifier": config["id"], "CFBundleExecutable": executable,
                "CFBundlePackageType": "APPL", "CFBundleIconFile": "Wikit.icns",
                "CFBundleShortVersionString": desktop["version"],
                "CFBundleVersion": str(config["build"]),
                "LSMinimumSystemVersion": config["macos_minimum"], "NSHighResolutionCapable": True,
            }, output_file)
        engine = release / "zebkit"
        frameworks = app / "Contents/Frameworks"
        frameworks.mkdir()
        framework = frameworks / "Zebkit.framework"
        run("ditto", engine / framework.name, framework)
        for item in engine.iterdir():
            if item.is_file():
                shutil.copy2(item, resources / item.name)
        run("install_name_tool", "-rpath", "@executable_path/zebkit",
            "@executable_path/../Frameworks", bin_dir / executable)
        for helper in sorted(framework.rglob("*.app"), key=lambda path: -len(path.parts)):
            run("codesign", "--force", "--sign", "-", helper)
        run("codesign", "--force", "--sign", "-", framework)
        run("codesign", "--force", "--sign", "-", app)
        run("codesign", "--verify", "--deep", "--strict", app)
    elif system == "Linux":
        shutil.copy2(ROOT / "client/assets/icon.png", app / "wikit.png")
        (app / "wikit.desktop").write_text("[Desktop Entry]\nType=Application\nName=Wikit\nExec=wikit-desktop\nIcon=wikit\nCategories=Education;Dictionary;\n")
    return app


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "target/wikit-desktop")
    parser.add_argument("--open", action="store_true")
    args = parser.parse_args()
    app = package(args.out.resolve())
    print(app)
    if args.open:
        run("open", app) if platform.system() == "Darwin" else subprocess.Popen([str(app / ("wikit-desktop.exe" if platform.system() == "Windows" else "wikit-desktop"))])
