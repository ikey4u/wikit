#!/usr/bin/env python3
"""Exercise real GPUI/zebkit lookup, embedded CSS/JS, relative CSS/image/font and PNG capture."""
import argparse
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def run(*args, **kwargs):
    return subprocess.run([str(arg) for arg in args], cwd=ROOT, check=True, **kwargs)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, default=ROOT / "artifacts/desktop-smoke.png")
    parser.add_argument("--no-sandbox", action="store_true", help="explicit opt-in for restricted CI hosts")
    parser.add_argument("--no-build", action="store_true", help="use binaries already built by CI or a prior cargo build")
    args = parser.parse_args()
    if not args.no_build:
        run("cargo", "build", "--locked", "-p", "wikit", "-p", "wikit-desktop")
    metadata = json.loads(subprocess.check_output(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=ROOT))
    debug = Path(metadata["target_directory"]) / "debug"
    suffix = ".exe" if platform.system() == "Windows" else ""
    args.out = args.out.resolve()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="wikit-desktop-") as temporary:
        directory = Path(temporary)
        (directory / "state").mkdir()
        (directory / "state/client.json").write_text('{"sources":[],"appearance":"system"}')
        (directory / "smoke.txt").write_text('hello\n<p id="meaning">A real dictionary rendered by zebkit. 中文词条</p><img id="media" src="picture.svg">\n</>\n', encoding="utf-8")
        (directory / "picture.svg").write_text('<svg xmlns="http://www.w3.org/2000/svg" width="320" height="140"><rect width="320" height="140" fill="#5260d4"/><circle cx="160" cy="70" r="42" fill="#4ecdc4"/></svg>')
        # This imported stylesheet, image and font must be fetched through wikit-page:.
        font_rule = ""
        if shutil.which("fc-match"):
            font = Path(subprocess.check_output(["fc-match", "-f", "%{file}", "sans"], text=True))
            if font.is_file():
                shutil.copy2(font, directory / "font.ttf")
                font_rule = '@font-face{font-family:Smoke;src:url("font.ttf")}#meaning{font-family:Smoke}'
        (directory / "relative.css").write_text('#meaning{color:rgb(41, 87, 133);font-size:24px}' + font_rule)
        (directory / "style.css").write_text('@import url("relative.css");body{background:#f4f6fc}h2{font-size:36px}')
        (directory / "script.js").write_text('''window.addEventListener("load", async () => {
  await document.fonts.ready;
  const text = document.getElementById("meaning"), image = document.getElementById("media");
  window.__wikitSmoke = getComputedStyle(text).color === "rgb(41, 87, 133)" && image.naturalWidth === 320
    && document.fonts.status === "loaded"
    && (!FONT_REQUIRED || Array.from(document.fonts).some(font => font.family === "Smoke" && font.status === "loaded"));
  document.title = window.__wikitSmoke ? "Wikit resources ready" : "Wikit resource failure";
});'''.replace("FONT_REQUIRED", "true" if font_rule else "false"))
        (directory / "smoke.toml").write_text('name="Smoke dictionary"\ncss=["style.css"]\njs=["script.js"]\n')
        run(debug / ("wikit" + suffix), "dict", "--create", directory / "smoke.txt", "--output", directory / "smoke.wikit")
        command = [debug / ("wikit-desktop" + suffix), "--data-dir", directory / "state", "--dictionary", directory / "smoke.wikit", "--word", "hello", "--smoke-test", args.out]
        if args.no_sandbox:
            command.append("--no-sandbox")
        env = dict(os.environ)
        if platform.system() == "Linux" and not env.get("DISPLAY"):
            if not shutil.which("xvfb-run"):
                raise SystemExit("A graphical display or xvfb-run is required")
            command = ["xvfb-run", "-a", "-s", "-screen 0 1280x900x24", *command]
        run(*command, env=env, timeout=65)


if __name__ == "__main__":
    main()
