"""Capture the exact Wikit window from an extracted macOS distribution."""

import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import time

from PIL import Image

from desktop_lookup_artwork import contains_artwork
from desktop_review_pages import capture_reading_routes, capture_routes, dictionary_remove_button, seed_notes


WINDOW_QUERY = r"""
import AppKit
import CoreGraphics

guard CGDisplayIsActive(CGMainDisplayID()) != 0 else { exit(3) }
let session = CGSessionCopyCurrentDictionary() as? [String: Any] ?? [:]
guard session["CGSSessionScreenIsLocked"] as? Bool != true else { exit(3) }
let pid = Int32(CommandLine.arguments[1])!
let targetWindow = CommandLine.arguments.count == 3 ? UInt32(CommandLine.arguments[2]) : nil
if CommandLine.arguments.count == 3 && CommandLine.arguments[2] == "activate" {
    guard let application = NSRunningApplication(processIdentifier: pid),
          application.activate(options: []) else { exit(4) }
    exit(0)
}
if CommandLine.arguments.count == 4 {
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          let x = Double(CommandLine.arguments[2]),
          let y = Double(CommandLine.arguments[3]) else { exit(4) }
    let position = CGPoint(x: x, y: y)
    for type in [CGEventType.leftMouseDown, .leftMouseUp] {
        guard let event = CGEvent(mouseEventSource: nil, mouseType: type,
                                  mouseCursorPosition: position, mouseButton: .left)
        else { exit(4) }
        event.post(tap: .cghidEventTap)
    }
    exit(0)
}
if CommandLine.arguments.count == 3 && targetWindow == nil {
    guard NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { exit(4) }
    let key = CommandLine.arguments[2]
    let shortcuts: [String: (UInt16, CGEventFlags)] = [
        "select-all": (0, .maskCommand), "paste": (9, .maskCommand),
        "return": (36, []), "escape": (53, []),
    ]
    guard let (code, flags) = shortcuts[key] else { exit(4) }
    for down in [true, false] {
        guard let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)
        else { exit(4) }
        event.flags = flags
        event.post(tap: .cghidEventTap)
        Thread.sleep(forTimeInterval: 0.025)
    }
    exit(0)
}
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                       kCGNullWindowID) as? [[String: Any]] ?? []
for window in windows {
    if window[kCGWindowOwnerPID as String] as? Int32 == pid,
       window[kCGWindowLayer as String] as? Int == 0,
       let number = window[kCGWindowNumber as String] as? UInt32,
       targetWindow == nil || targetWindow == number,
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


def capture_pages(locator, pid, window, entry, output, work, fixture, removal_only=False):
    def active_region():
        query = subprocess.run([locator, str(pid), window], text=True, capture_output=True, timeout=5)
        number, _, region = query.stdout.strip().partition(" ")
        return region if not query.returncode and number == window and region != "-" else None

    region = active_region()
    if region is None:
        subprocess.run([locator, str(pid), "activate"], timeout=5)
        for _ in range(10):
            time.sleep(0.3)
            region = active_region()
            if region is not None:
                break
    if region is None:
        raise RuntimeError("The Wikit window did not become active for navigation screenshots")
    left, top, width, height = map(int, region.split(","))

    def click(x, y):
        if active_region() != region:
            return False
        event = subprocess.run([locator, str(pid), str(left + x), str(top + y)], timeout=5)
        return event.returncode == 0

    path = work / "navigation.png"

    def screenshot():
        if active_region() != region:
            return None
        path.unlink(missing_ok=True)
        methods = [("-l", window)] if fixture is None else [("-R", region), ("-l", window)]
        for mode, target in methods:
            result = subprocess.run(["screencapture", "-o", "-x", mode, target, path], timeout=15)
            if result.returncode == 0 and path.is_file():
                with Image.open(path) as image:
                    return image.convert("RGB")
        return None

    def key(name):
        if active_region() != region:
            return False
        event = subprocess.run([locator, str(pid), name], timeout=5)
        return event.returncode == 0

    def write(value):
        subprocess.run(["pbcopy"], input=value, text=True, check=True, timeout=5)
        time.sleep(0.15)
        return key("paste")

    try:
        if removal_only:
            output.mkdir(parents=True, exist_ok=True)
            for x, y in [(60, 320), (width - 66, 205)]:
                if not click(x, y):
                    raise RuntimeError("The Wikit window lost focus before opening the removal prompt")
                time.sleep(0.8)
            button = dictionary_remove_button(screenshot(), (width, height))
            if button is None or not click(*button):
                raise RuntimeError("Could not locate the macOS dictionary removal action")
            time.sleep(0.8)
            confirmation = screenshot()
            if confirmation is None:
                raise RuntimeError("Could not capture the macOS removal prompt")
            confirmation.save(output / "remove-source.png")
            key("escape")
            return
        if fixture is None:
            output.mkdir(parents=True, exist_ok=True)
            entry.save(output / "welcome.png")
            if click(60, 320):
                time.sleep(0.8)
                library = screenshot()
                if library is not None and library.tobytes() != entry.convert("RGB").tobytes():
                    library.save(output / "library-empty.png")
            return
        captured = capture_routes(output, entry, (width, height), 40, click, screenshot)
        if captured:
            captured.update(capture_reading_routes(output, (width, height), 40, click, screenshot,
                                                  write, key, work, fixture))
        print("Captured desktop navigation:", ", ".join(sorted(captured)))
        if "settings" not in captured and "library" not in captured:
            raise RuntimeError("The Wikit fixture did not navigate to the dictionary library or settings")
    finally:
        path.unlink(missing_ok=True)


def capture_empty(locator, binary, output, work):
    state = work / "empty"
    state.mkdir()
    path = work / "welcome.png"
    with subprocess.Popen([binary, "--data-dir", state]) as app:
        try:
            for _ in range(35):
                query = subprocess.run([locator, str(app.pid)], text=True, capture_output=True, timeout=5)
                window, _, region = query.stdout.strip().partition(" ")
                if app.poll() is not None or query.returncode == 3:
                    break
                if window.isdecimal() and region and region != "-" and (state / "client.json").is_file():
                    time.sleep(0.8)
                    result = subprocess.run(["screencapture", "-o", "-x", "-l", window, path], timeout=15)
                    if result.returncode == 0 and path.is_file():
                        with Image.open(path) as image:
                            capture_pages(locator, app.pid, window, image, output, work, None)
                        return
                time.sleep(1)
            print("Could not capture the empty Wikit library on macOS", flush=True)
        finally:
            if app.poll() is None:
                app.terminate()


def capture(archive: Path, screenshot: Path, review: Path | None = None, removal_only=False) -> None:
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
        if review is not None:
            seed_notes(state)
            if not removal_only:
                capture_empty(locator, binary, review, root)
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
                                        if review is not None:
                                            capture_pages(locator, app.pid, window, capture, review, root,
                                                          fixture, removal_only=removal_only)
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
    parser.add_argument("--review-dir", type=Path)
    parser.add_argument("--removal-only", action="store_true")
    args = parser.parse_args()
    if args.removal_only and args.review_dir is None:
        parser.error("--removal-only requires --review-dir")
    capture(args.archive.resolve(), args.screenshot.resolve(), args.review_dir, args.removal_only)
