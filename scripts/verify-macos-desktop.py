"""Capture the exact Wikit window from an extracted macOS distribution."""

import argparse
import json
from pathlib import Path
import struct
import subprocess
import tempfile
import time


WINDOW_QUERY = """
import CoreGraphics
import Foundation

guard CGDisplayIsActive(CGMainDisplayID()) != 0 else { exit(3) }
let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
guard session["CGSSessionScreenIsLocked"] as? Bool != true else { exit(3) }
let pid = Int32(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                       kCGNullWindowID) as? [[String: Any]] ?? []
for window in windows {
    if window[kCGWindowOwnerPID as String] as? Int32 == pid,
       window[kCGWindowLayer as String] as? Int == 0,
       let number = window[kCGWindowNumber as String] as? UInt32 {
        print(number)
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
                    window = query.stdout.strip()
                    snapshot = state / "client.json"
                    history = json.loads(snapshot.read_text()).get("history", []) if snapshot.is_file() else []
                    if window.isascii() and window.isdecimal() and any(item["word"] == "hello" for item in history):
                        break
                    time.sleep(1)
                else:
                    raise RuntimeError("Wikit did not open a window with the lookup fixture")
                time.sleep(2)
                capture_path = root / "capture.png"
                subprocess.run(["screencapture", "-o", "-x", "-l", window, capture_path], check=True, timeout=15)
                png = capture_path.read_bytes()
                header = png[:24]
                if len(header) != 24 or header[:8] != b"\x89PNG\r\n\x1a\n" or min(struct.unpack(">II", header[16:24])) < 320:
                    raise RuntimeError("macOS window capture did not produce a full-size PNG")
                screenshot.write_bytes(png)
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
