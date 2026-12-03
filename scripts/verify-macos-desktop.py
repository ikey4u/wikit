"""Capture the exact Wikit window from an extracted macOS distribution."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time

from PIL import Image

from desktop_lookup_artwork import contains_artwork


WINDOW_QUERY = r"""
import AppKit
import CoreGraphics

guard CGDisplayIsActive(CGMainDisplayID()) != 0 else { exit(3) }
let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
guard session["CGSSessionScreenIsLocked"] as? Bool != true else { exit(3) }
let pid = Int32(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                       kCGNullWindowID) as? [[String: Any]] ?? []
for window in windows {
    if window[kCGWindowOwnerPID as String] as? Int32 == pid,
       window[kCGWindowLayer as String] as? Int == 0,
       let number = window[kCGWindowNumber as String] as? UInt32,
       let bounds = window[kCGWindowBounds as String] as? NSDictionary,
       let rect = CGRect(dictionaryRepresentation: bounds as CFDictionary) {
        let isFront = NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
        let region = [rect.minX, rect.minY, rect.width, rect.height]
            .map { String(Int($0)) }.joined(separator: ",")
        print("\(number) \(isFront ? region : "-")")
        break
    }
}
"""


def capture(archive: Path, screenshot: Path) -> None:
    fixture = Path(__file__).resolve().parents[1] / "client/desktop/tests/fixtures/lookup/smoke.wikit"
    with tempfile.TemporaryDirectory(prefix="wikit-mac-window-") as work:
        root = Path(work)
        source = root / "window.swift"
        locator = root / "window"
        source.write_text(WINDOW_QUERY)
        subprocess.run(["xcrun", "swiftc", source, "-o", locator], check=True, timeout=90)
        subprocess.run(["ditto", "-x", "-k", archive, root], check=True, timeout=90)
        binary = root / "Wikit.app/Contents/MacOS/wikit-desktop"
        state = root / "state"
        state.mkdir()
        with subprocess.Popen([binary, "--data-dir", state, "--dictionary", fixture,
                               "--word", "hello"]) as app:
            try:
                for _ in range(45):
                    if app.poll() is not None:
                        raise RuntimeError(f"Wikit exited before capture with status {app.returncode}")
                    query = subprocess.run([locator, str(app.pid)], text=True, capture_output=True, timeout=5)
                    if query.returncode == 3:
                        raise RuntimeError("macOS window capture requires an active, unlocked display")
                    query.check_returncode()
                    window, _, region = query.stdout.strip().partition(" ")
                    snapshot = state / "client.json"
                    history = json.loads(snapshot.read_text()).get("history", []) if snapshot.is_file() else []
                    if window.isascii() and window.isdecimal() and any(item["word"] == "hello" for item in history):
                        for kind, target in [("-l", window), ("-R", region)]:
                            if not target or target == "-":
                                continue
                            capture_path = root / "capture.png"
                            capture_path.unlink(missing_ok=True)
                            subprocess.run(["screencapture", "-o", "-x", kind, target, capture_path], timeout=15)
                            if capture_path.is_file():
                                with Image.open(capture_path) as capture:
                                    if contains_artwork(capture):
                                        screenshot.write_bytes(capture_path.read_bytes())
                                        return
                                # Keep the last actual window capture for diagnosis.
                                if kind == "-l":
                                    screenshot.with_name(f"{screenshot.stem}-shell.png").write_bytes(capture_path.read_bytes())
                    time.sleep(1)
                raise RuntimeError("Dictionary artwork did not appear in the macOS window capture")
            finally:
                if app.poll() is None:
                    app.terminate()
                    try:
                        app.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        app.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("screenshot", type=Path)
    args = parser.parse_args()
    capture(args.archive.resolve(), args.screenshot.resolve())
