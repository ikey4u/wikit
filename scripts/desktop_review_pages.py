"""Capture repeatable navigation through the normal desktop window."""
import json
import time

from desktop_lookup_artwork import contains_artwork


def seed_notes(state):
    """Give the review window one saved note without modifying user settings."""
    (state / "client.json").write_text(
        json.dumps({
            "appearance": "light",
            "word_notes": [{"id": 1, "title": "hello", "text": "A saved note from the review fixture."}],
        }),
        encoding="utf-8",
    )


def dictionary_remove_button(image, logical_size):
    if image is None:
        return None
    width, height = logical_size
    scale_x, scale_y = image.width / width, image.height / height
    points = []
    for y in range(round(327 * scale_y), min(round(520 * scale_y), image.height)):
        for x in range(round((width - 125) * scale_x), round((width - 20) * scale_x)):
            red, green, blue = image.getpixel((x, y))[:3]
            if red > 115 and red - green > 48 and red - blue > 37:
                points.append((x, y))
    if not points:
        return None
    first_row = min(point[1] for point in points)
    button = [(x, y) for x, y in points if y < first_row + round(24 * scale_y)]
    return (round(sum(x for x, _ in button) / len(button) / scale_x),
            round(sum(y for _, y in button) / len(button) / scale_y))


def capture_routes(output, entry, logical_size, top_inset, click, screenshot):
    captured = set()
    width, height = logical_size
    margin = top_inset - 40
    right = width - 66
    settings = (60, height - 34)
    sources = (60, 458 + margin)
    # Outer window coordinates in logical pixels. The normal release window uses the full sidebar.
    if width < 900 or height < 600:
        return captured
    routes = [
        ("favorites-empty", [(60, 200 + margin)]),
        ("history", [(60, 240 + margin)]),
        ("clear-history", [(right, 116 + margin)]),
        ("notes", [(60, 280 + margin)]),
        ("note", [(278, 166 + margin)]),
        ("note-edit", [(60, 280 + margin), (width - 44, 91 + margin)]),
        ("library", [(60, 320 + margin)]),
        ("dictionary", [(right, 205 + margin)]),
        ("add-source", [sources]),
        ("import", [(right, 170 + margin)]),
        ("download", [sources, (right, 242 + margin)]),
        ("connect", [sources, (right, 314 + margin)]),
        ("settings", [settings]),
        ("appearance", [(right, 174 + margin)]),
        ("reading", [settings, (right, 258 + margin)]),
        ("shortcuts", [settings, (right, 425 + margin)]),
        ("about", [settings, (right, 510 + margin)]),
    ]
    previous = entry.convert("RGB").tobytes()
    output.mkdir(parents=True, exist_ok=True)
    for name, positions in routes:
        for x, y in positions:
            if not click(x, y):
                return captured
            time.sleep(0.4)
        deadline = time.monotonic() + 4
        while time.monotonic() < deadline:
            time.sleep(0.4)
            image = screenshot()
            if image is None:
                return captured
            pixels = image.tobytes()
            if pixels != previous and not contains_artwork(image):
                image.save(output / f"{name}.png")
                previous = pixels
                captured.add(name)
                break
    return captured


def capture_reading_routes(output, logical_size, top_inset, click, screenshot, write, key, work, fixture):
    """Exercise normal reading and file forms with an isolated dictionary."""
    import functools
    import http.server
    import shutil
    import socketserver
    import threading
    from urllib.parse import parse_qs, urlsplit

    width, height = logical_size
    margin = top_inset - 40
    settings = (60, height - 34)
    library = (60, 320 + margin)
    add = (width - 69, 91 + margin)
    download = (width - 66, 241 + margin)
    search = (60, 160 + margin)
    query = (350, 79 + margin)
    preview = (60, height - 74)
    captures = set()

    def tap(point):
        if not click(*point):
            return False
        time.sleep(0.45)
        return True

    def snap(name, delay=0.7):
        time.sleep(delay)
        frame = screenshot()
        if frame is not None:
            frame.save(output / f"{name}.png")
            captures.add(name)

    def search_button():
        image = screenshot()
        if image is None or width < 980:
            return None
        scale = image.width / width
        row = round((68 + margin) * scale)
        start = None
        # The search button moves when history and favorite controls appear.
        for x in range(round(475 * scale), min(round(790 * scale), image.width)):
            red, green, blue = image.getpixel((x, row))[:3]
            if green > red + 9 and green > blue + 4 and green < 140:
                if start is None:
                    start = x
            elif start is not None:
                if x - start >= 25 * scale:
                    return (round((start + x) / (2 * scale)), 79 + margin)
                start = None
        return None

    def submit(point, text, button=None):
        if not tap(point) or not key("select-all") or not write(str(text)):
            return False
        time.sleep(0.4)
        if point == query:
            button = search_button()
        return tap(button) if button else key("return")

    # Press Escape from the dictionary input to reach its normal home state.
    if tap(search) and tap(query) and key("escape"):
        snap("home")
    if tap(search) and submit(query, "hell"):
        snap("results")
        if tap((313, 229 + margin)):
            time.sleep(1)
            frame = screenshot()
            if frame is not None and contains_artwork(frame):
                if tap((width - 265, 88 + margin)):
                    snap("picker")
                if tap((60, 200 + margin)) and tap(search) and tap((width - 32, 79 + margin)) and tap((60, 200 + margin)):
                    snap("favorites")
    if tap(search) and submit(query, "zzqx"):
        snap("no-results")
    # Navigate to a fresh preview before trying the missing path, so any
    # initial error won't be obscured by an already loaded website surface.
    preview_file = work / "review.html"
    preview_file.write_text(
        '<!doctype html><meta charset="utf-8"><title>Preview fixture</title>'
        '<main><h1>ginkgo</h1><p>银杏。叶片呈扇形的落叶乔木。</p></main>',
        encoding="utf-8",
    )
    address = (488, 158 + margin)
    refresh = (width - 177, 158 + margin)
    preview_word = (width - 284, 158 + margin)
    refresh_word = (width - 44, 158 + margin)
    preview_source = (width - 62, 72 + margin)
    begin_download = (width - 62, 158 + margin)
    if tap(preview) and submit(preview_word, "hello", refresh_word):
        snap("preview", 1.4)
        if tap(preview_source) and submit(address, preview_file, refresh):
            snap("local-html-preview", 1.4)
        tap(preview_source)

    if (tap((60, 200 + margin)) and tap((408, 174 + margin)) and tap(settings)
            and tap((width - 66, 174 + margin)) and tap((302, 238 + margin))):
        snap("night", 1.4)
        tap(settings)
        tap((width - 66, 174 + margin))
        tap((339, 191 + margin))

    class LoopbackServer(http.server.ThreadingHTTPServer):
        def server_bind(self):
            # The endpoint has a fixed loopback address. Avoid the default
            # reverse DNS lookup, which can trigger macOS local network consent.
            socketserver.TCPServer.server_bind(self)
            self.server_name = "localhost"
            self.server_port = self.server_address[1]

    class Downloads(http.server.SimpleHTTPRequestHandler):
        def do_GET(self):
            if self.path == "/Review.wikit":
                time.sleep(2)
            super().do_GET()

    shutil.copyfile(fixture, work / "Review.wikit")
    handler = functools.partial(Downloads, directory=work)
    with LoopbackServer(("127.0.0.1", 0), handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        url = f"http://127.0.0.1:{server.server_port}"
        try:
            if all(tap(point) for point in (library, add, download)) and submit(address, url + "/missing.wikit", begin_download):
                snap("import-error")
            if all(tap(point) for point in (library, add, download)) and submit(address, url + "/Review.wikit", begin_download):
                snap("import-progress", 0.3)
                snap("import-success", 2.5)
        finally:
            server.shutdown()
    class OnlineDictionary(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            request = urlsplit(self.path)
            if request.path == "/wikit/list":
                body = json.dumps([{"name": "Review online dictionary", "id": "review"}])
            elif request.path == "/wikit/query":
                if self.server.fail_lookup:
                    self.send_error(503, "Review service unavailable")
                    return
                matches = [["hello", '<p>Online dictionary fixture.</p>'
                            '<p><a href="sound://missing.wav">Play pronunciation</a></p>']]
                body = json.dumps(matches if parse_qs(request.query).get("word") == ["hello"] else [])
            elif request.path in ("/wikit/style", "/wikit/script", "/wikit/base"):
                body = ""
            else:
                self.send_error(404)
                return
            data = body.encode()
            self.send_response(200)
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

    with LoopbackServer(("127.0.0.1", 0), OnlineDictionary) as server:
        server.fail_lookup = False
        threading.Thread(target=server.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{server.server_port}"
        connect = (width - 66, 312 + margin)
        try:
            if all(tap(point) for point in (library, add, connect)) and submit(address, base + "/missing", begin_download):
                snap("connection-error")
            if all(tap(point) for point in (library, add, connect)) and submit(address, base, begin_download):
                time.sleep(1)
                # The downloaded local fixture is the second row; the new server book is third.
                if tap((60, 496 + margin)):
                    time.sleep(1.2)
                if submit(query, "hello"):
                    snap("online", 1.0)
                    if tap((313, 285 + margin)):
                        snap("audio-error", 1.0)
                    if tap(preview) and submit(preview_word, "hello", refresh_word):
                        snap("preview-error", 1.0)
                    tap(search)
                    server.fail_lookup = True
                    if submit(query, "hello"):
                        snap("lookup-error", 1.0)
        finally:
            server.shutdown()
    if tap(library) and tap((width - 66, 205 + margin)):
        removal = dictionary_remove_button(screenshot(), logical_size)
        if removal and tap(removal):
            snap("remove-source")
            key("escape")
    return captures
