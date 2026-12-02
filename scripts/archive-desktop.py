"""Build, verify and archive the desktop application on its target operating system."""
import argparse
import hashlib
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def verify(bundle, system):
    if system == "Darwin":
        binary = bundle / "Contents/MacOS/wikit-desktop"
        runtime = bundle / "Contents/Frameworks/Zebkit.framework"
        assert runtime.is_dir() and (runtime / "Zebkit").is_file()
        subprocess.run(["codesign", "--verify", "--deep", "--strict", bundle], check=True)
    elif system == "Windows":
        binary = bundle / "wikit-desktop.exe"
        for name in ["zebkit.dll", "icudtl.dat"]:
            if not (bundle / name).is_file():
                raise RuntimeError(f"Missing runtime file {name}")
    else:
        binary = bundle / "wikit-desktop"
        for name in ["libzebkit.so.1", "zebkit-helper", "icudtl.dat"]:
            if not (bundle / "zebkit" / name).is_file():
                raise RuntimeError(f"Missing runtime file {name}")
    output = subprocess.check_output([binary, "--version"], cwd=bundle, text=True, timeout=60)
    if "Wikit " not in output:
        raise RuntimeError("Packaged executable failed version check")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    import re
    if not re.fullmatch(r"desktop-v[0-9A-Za-z.-]+", args.tag):
        parser.error("expected a desktop-v release tag")
    system = platform.system()
    arch = platform.machine().lower()
    platform_name = {("Darwin","arm64"):"macos-arm64", ("Linux","x86_64"):"linux-x64",
                     ("Windows","amd64"):"windows-x64"}[(system,arch)]
    args.out.mkdir(parents=True, exist_ok=True)
    base = f"wikit-{args.tag}-{platform_name}"
    archive = args.out.resolve() / (base + (".tar.gz" if system == "Linux" else ".zip"))
    with tempfile.TemporaryDirectory() as directory:
        stage = Path(directory)
        subprocess.run([os.sys.executable, ROOT/"scripts/package-desktop.py", "--out", stage], check=True)
        bundle = stage / ("Wikit.app" if system == "Darwin" else "Wikit")
        verify(bundle, system)
        restored = stage/"unpacked"
        restored.mkdir()
        if system == "Darwin":
            subprocess.run(["ditto","-c","-k","--sequesterRsrc","--keepParent",bundle,archive],check=True)
            subprocess.run(["ditto","-x","-k",archive,restored],check=True)
        elif system == "Linux":
            with tarfile.open(archive,"w:gz",compresslevel=5) as tar:
                tar.add(bundle,arcname=bundle.name)
            with tarfile.open(archive) as tar:
                tar.extractall(restored,filter="data")
        else:
            shutil.make_archive(str(archive.with_suffix("")),"zip",stage,bundle.name)
            with zipfile.ZipFile(archive) as zipped:
                zipped.extractall(restored)
        verify(restored/bundle.name,system)
    with archive.open("rb") as stream:
        digest=hashlib.file_digest(stream,"sha256").hexdigest()
    print(f"{digest}  {archive.name}")


if __name__ == "__main__":
    main()
