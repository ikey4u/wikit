#!/usr/bin/env python3
"""Install the pinned official mobile package from a release or a local archive."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = "0.7.1"
HASHES = {
    "android": "813397bcef84fa413b489d392267fc45d7b25dd9858330ef7037cf2e84b71ec6",
    "ios": "b9d3e06a26ded147ac22060e25bc98cdefe5b4815feef55eed287d894d3759d4",
}


def prepare(platform):
    name = f"zebkit-{VERSION}-{platform}"
    directory = ROOT / "client/mobile/vendor"
    directory.mkdir(exist_ok=True)
    destination = directory / name
    if (destination / ".verified").is_file():
        return
    with tempfile.TemporaryDirectory(dir=directory) as stage:
        archive = Path(stage) / (name + ".tar.xz")
        if source := os.getenv("ZEBKIT_ARCHIVES"):
            shutil.copyfile(Path(source) / archive.name, archive)
        else:
            subprocess.run(["curl", "-fL", "--retry", "3", "-o", archive,
                            f"https://github.com/ikey4u/zebkit/releases/download/v{VERSION}/{archive.name}"], check=True)
        with archive.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != HASHES[platform]:
                raise SystemExit(f"Checksum mismatch for {name}")
        with tarfile.open(archive) as package:
            package.extractall(stage, filter="data")
        (Path(stage) / name / ".verified").touch()
        try:
            (Path(stage) / name).rename(destination)
        except OSError:
            # Another build may have installed the same verified archive first.
            if not (destination / ".verified").is_file():
                raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("platform", choices=HASHES)
    prepare(parser.parse_args().platform)
