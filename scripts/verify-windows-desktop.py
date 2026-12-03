"""Check a normal launch, visible dictionary artwork and WM_CLOSE on Windows CI."""
import ctypes
from ctypes import wintypes
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import zipfile

from PIL import ImageGrab

from desktop_lookup_artwork import contains_artwork
from desktop_review_pages import capture_reading_routes, capture_routes, seed_notes

def visible_window(user, process_id):
    windows = []
    callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

    @callback
    def visit(handle, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(handle, ctypes.byref(owner))
        if owner.value == process_id and user.IsWindowVisible(handle):
            title = ctypes.create_unicode_buffer(256)
            user.GetWindowTextW(handle, title, len(title))
            if title.value == 'Wikit':
                windows.append(handle)
        return True

    user.EnumWindows(visit, 0)
    return windows[0] if windows else None


def window_box(user, handle):
    rect = wintypes.RECT()
    user.GetWindowRect(handle, ctypes.byref(rect))
    return (max(0, rect.left), max(0, rect.top),
            min(rect.right, user.GetSystemMetrics(0)), min(rect.bottom, user.GetSystemMetrics(1)))


def close_window(user, process, handle):
    if not user.PostMessageW(handle, 0x0010, 0, 0):  # WM_CLOSE
        raise ctypes.WinError()
    try:
        result = process.wait(timeout=30)
    except subprocess.TimeoutExpired as error:
        window_visible = bool(user.IsWindowVisible(handle))
        raise RuntimeError(f"Wikit hung after WM_CLOSE (window visible: {window_visible})") from error
    if result:
        raise RuntimeError(f"Wikit exited with status {result} after WM_CLOSE")


def capture_pages(user, handle, box, entry, output, work, fixture=None):
    user.SetForegroundWindow(handle)
    dpi = user.GetDpiForWindow(handle) or 96
    scale = dpi / 96

    def click(x, y):
        point = wintypes.POINT(box[0] + round(x * scale), box[1] + round(y * scale))
        target = user.WindowFromPoint(point)
        if not target or user.GetAncestor(target, 2) != handle:  # GA_ROOT
            return False
        user.SetCursorPos(point.x, point.y)
        user.mouse_event(0x0002, 0, 0, 0, 0)  # Left down
        user.mouse_event(0x0004, 0, 0, 0, 0)  # Left up
        return True

    def screenshot():
        if not user.IsWindowVisible(handle):
            return None
        return ImageGrab.grab(bbox=box).convert("RGB")

    def press(virtual_key, modifiers=()):
        for modifier in modifiers:
            user.keybd_event(modifier, 0, 0, 0)
        user.keybd_event(virtual_key, 0, 0, 0)
        user.keybd_event(virtual_key, 0, 2, 0)
        for modifier in reversed(modifiers):
            user.keybd_event(modifier, 0, 2, 0)

    def key(name):
        if user.GetAncestor(user.GetForegroundWindow(), 3) != handle:  # GA_ROOTOWNER
            return False
        if name == "select-all":
            press(ord("A"), (0x11,))  # Ctrl
        else:
            press({"return": 0x0d, "escape": 0x1b}[name])
        return True

    def write(value):
        if user.GetAncestor(user.GetForegroundWindow(), 3) != handle:  # GA_ROOTOWNER
            return False
        for character in value:
            code = user.VkKeyScanW(character)
            if code == -1:
                return False
            modifiers = tuple(virtual_key for mask, virtual_key in ((1, 0x10), (2, 0x11), (4, 0x12))
                              if (code >> 8) & mask)
            press(code & 0xff, modifiers)
        return True

    width, height = (round(dimension / scale) for dimension in entry.size)
    if fixture is None:
        output.mkdir(parents=True, exist_ok=True)
        entry.save(output / "welcome.png")
        if click(60, 316):
            time.sleep(0.7)
            library = screenshot()
            if library is not None and library.tobytes() != entry.tobytes():
                library.save(output / "library-empty.png")
        return set()

    captured = capture_routes(output, entry, (width, height), 36, click, screenshot)
    if captured:
        captured.update(capture_reading_routes(output, (width, height), 36, click, screenshot,
                                               write, key, work, fixture))
    return captured


def review_empty(user, binary, work, output):
    state = work / "empty"
    state.mkdir()
    process = subprocess.Popen([binary, "--data-dir", state])
    try:
        deadline = time.monotonic() + 45
        while process.poll() is None and time.monotonic() < deadline:
            time.sleep(0.5)
            handle = visible_window(user, process.pid)
            if not handle or not (state / "client.json").is_file():
                continue
            box = window_box(user, handle)
            if box[2] <= box[0] or box[3] <= box[1]:
                continue
            time.sleep(0.7)
            entry = ImageGrab.grab(bbox=box).convert("RGB")
            capture_pages(user, handle, box, entry, output, work)
            close_window(user, process, handle)
            return
        raise RuntimeError("Wikit did not start with a new library")
    finally:
        if process.poll() is None:
            process.kill()
            process.wait()


def verify(archive_dir, screenshot, review=None):
    archive, = archive_dir.glob('*-windows-x64.zip')
    root = Path(__file__).resolve().parents[1]
    fixture = root / 'client/desktop/tests/fixtures/lookup/smoke.wikit'
    user = ctypes.windll.user32
    user.WindowFromPoint.argtypes = (wintypes.POINT,)
    user.WindowFromPoint.restype = wintypes.HWND
    user.GetForegroundWindow.restype = wintypes.HWND
    user.VkKeyScanW.argtypes = (wintypes.WCHAR,)
    user.VkKeyScanW.restype = ctypes.c_short
    user.GetAncestor.argtypes = (wintypes.HWND, wintypes.UINT)
    user.GetAncestor.restype = wintypes.HWND
    user.SetProcessDPIAware()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        with zipfile.ZipFile(archive) as package:
            package.extractall(work)
        state = work / 'state'
        state.mkdir()
        if review is not None:
            seed_notes(state)
        else:
            (state / 'client.json').write_text(json.dumps({'sources': [], 'appearance': 'system'}))
        binary = work / 'Wikit/wikit-desktop.exe'
        process = subprocess.Popen([binary, '--data-dir', state, '--dictionary', fixture, '--word', 'hello'])
        handle = None
        visible = False
        navigated = None
        try:
            deadline = time.monotonic() + 45
            while process.poll() is None and time.monotonic() < deadline:
                time.sleep(1)
                handle = visible_window(user, process.pid)
                if not handle:
                    continue
                box = window_box(user, handle)
                if box[2] <= box[0] or box[3] <= box[1]:
                    continue
                image = ImageGrab.grab(bbox=box).convert('RGB')
                if contains_artwork(image):
                    image.save(screenshot)
                    if review is not None:
                        captures = capture_pages(user, handle, box, image, review, work, fixture)
                        print("Captured desktop navigation:", ", ".join(sorted(captures)))
                        navigated = "settings" in captures or "library" in captures
                    visible = True
                    break
            if not visible:
                raise RuntimeError('Dictionary artwork did not appear in the Wikit window')
            close_window(user, process, handle)
            if navigated is False:
                raise RuntimeError("The Wikit fixture did not navigate to the dictionary library or settings")
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()
        if review is not None:
            review_empty(user, binary, work, review)


if __name__ == '__main__':
    verify(Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]) if len(sys.argv) > 3 else None)
