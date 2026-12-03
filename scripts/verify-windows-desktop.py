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


def capture_pages(user, handle, box, entry, output):
    output.mkdir(parents=True, exist_ok=True)
    user.SetForegroundWindow(handle)
    if user.GetForegroundWindow() != handle:
        return

    # Move focus from the embedded reader to the native sidebar before sending shortcuts.
    dpi = user.GetDpiForWindow(handle) or 96
    user.SetCursorPos(box[0] + round(60 * dpi / 96), box[3] - round(34 * dpi / 96))
    user.mouse_event(0x0002, 0, 0, 0, 0)  # Left down
    user.mouse_event(0x0004, 0, 0, 0, 0)  # Left up
    time.sleep(0.75)
    settings = ImageGrab.grab(bbox=box).convert('RGB')
    previous = settings.tobytes()
    if previous == entry.tobytes() or contains_artwork(settings):
        return
    settings.save(output / 'settings.png')

    for key, name in [('2', 'favorites-empty'), ('3', 'history'), ('5', 'library')]:
        user.keybd_event(0x11, 0, 0, 0)  # Ctrl
        user.keybd_event(ord(key), 0, 0, 0)
        user.keybd_event(ord(key), 0, 2, 0)
        user.keybd_event(0x11, 0, 2, 0)
        deadline = time.monotonic() + 8
        while time.monotonic() < deadline and user.GetForegroundWindow() == handle:
            time.sleep(0.5)
            image = ImageGrab.grab(bbox=box).convert('RGB')
            pixels = image.tobytes()
            if pixels != previous and not contains_artwork(image):
                image.save(output / f'{name}.png')
                previous = pixels
                break


def verify(archive_dir, screenshot, review=None):
    archive, = archive_dir.glob('*-windows-x64.zip')
    root = Path(__file__).resolve().parents[1]
    fixture = root / 'client/desktop/tests/fixtures/lookup/smoke.wikit'
    user = ctypes.windll.user32
    user.SetProcessDPIAware()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        with zipfile.ZipFile(archive) as package:
            package.extractall(work)
        state = work / 'state'
        state.mkdir()
        (state / 'client.json').write_text(json.dumps({'sources': [], 'appearance': 'system'}))
        binary = work / 'Wikit/wikit-desktop.exe'
        process = subprocess.Popen([binary, '--data-dir', state, '--dictionary', fixture, '--word', 'hello'])
        handle = None
        visible = False
        try:
            deadline = time.monotonic() + 45
            while process.poll() is None and time.monotonic() < deadline:
                time.sleep(1)
                handle = visible_window(user, process.pid)
                if not handle:
                    continue
                rect = wintypes.RECT()
                user.GetWindowRect(handle, ctypes.byref(rect))
                box = (max(0, rect.left), max(0, rect.top), min(rect.right, user.GetSystemMetrics(0)),
                       min(rect.bottom, user.GetSystemMetrics(1)))
                if box[2] <= box[0] or box[3] <= box[1]:
                    continue
                image = ImageGrab.grab(bbox=box).convert('RGB')
                if contains_artwork(image):
                    image.save(screenshot)
                    if review is not None:
                        capture_pages(user, handle, box, image, review)
                    visible = True
                    break
            if not visible:
                raise RuntimeError('Dictionary artwork did not appear in the Wikit window')
            if not user.PostMessageW(handle, 0x0010, 0, 0):  # WM_CLOSE
                raise ctypes.WinError()
            if process.wait(timeout=30) != 0:
                raise RuntimeError('Closing the dictionary window returned an error')
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()


if __name__ == '__main__':
    verify(Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3]) if len(sys.argv) > 3 else None)
