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


def contains_artwork(image):
    colors = image.getcolors(image.width * image.height)
    for target, minimum in [((82, 96, 212), 1000), ((78, 205, 196), 400)]:
        count = sum(n for n, rgb in colors if all(abs(a - b) < 8 for a, b in zip(rgb, target)))
        if count < minimum:
            return False
    return True


def verify(archive_dir, screenshot):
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
                    visible = True
                    break
            if not visible:
                raise RuntimeError('Dictionary artwork did not appear in the Wikit window')
            user.PostMessageW(handle, 0x0010, 0, 0)  # WM_CLOSE
            if process.wait(timeout=20) != 0:
                raise RuntimeError('Closing the dictionary window returned an error')
        finally:
            if process.poll() is None:
                process.kill()
                process.wait()


if __name__ == '__main__':
    verify(Path(sys.argv[1]), Path(sys.argv[2]))
