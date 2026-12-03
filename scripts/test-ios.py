"""Run the simulator tests with two independent same-name pronunciation dictionaries."""
import functools
import http.server
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]


class DictionaryDownloads(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/Voices.mdx":
            # Give the UI test time to observe the live download state.
            time.sleep(4)
        super().do_GET()


def run(command):
    subprocess.run(["cargo", "build", "--locked", "-p", "wikit-server"], cwd=ROOT, check=True)
    target = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
    with tempfile.TemporaryDirectory() as tmp:
        for name in ("Local", "Online"):
            directory = Path(tmp) / name
            shutil.copytree(ROOT / "crates/wikit-client/tests/fixtures/audio", directory)
            shutil.copyfile(ROOT / f"client/mobile/ios/UITestFixtures/{name}.mdx", directory / "Voices.mdx")
        handler = functools.partial(DictionaryDownloads, directory=Path(tmp) / "Local")
        with http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler) as downloads:
            threading.Thread(target=downloads.serve_forever, daemon=True).start()
            with subprocess.Popen(
                [target / "debug/wikit-server", "-d", Path(tmp) / "Online/Voices.mdx", "--listen", "127.0.0.1:0"],
                stderr=subprocess.PIPE, text=True,
            ) as server:
                try:
                    banner = server.stderr.readline().strip()
                    prefix = "Wikit server listening on "
                    if not banner.startswith(prefix):
                        raise RuntimeError(f"Dictionary server failed to start: {banner}")
                    return subprocess.call([
                        *command, f"WIKIT_TEST_DOWNLOAD=http://127.0.0.1:{downloads.server_port}/Voices.mdx",
                        f"WIKIT_TEST_SERVER={banner[len(prefix):]}",
                    ])
                finally:
                    server.terminate()
                    downloads.shutdown()


if __name__ == "__main__":
    sys.exit(run(sys.argv[1:]))
