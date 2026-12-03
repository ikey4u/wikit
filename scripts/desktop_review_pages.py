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
