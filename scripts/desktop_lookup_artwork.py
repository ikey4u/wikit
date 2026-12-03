"""Pixel checks for the two colored regions in the desktop lookup fixture."""

from io import BytesIO

from PIL import ImageCms


def contains_artwork(image):
    image = image.convert("RGB")
    if profile := image.info.get("icc_profile"):
        image = ImageCms.profileToProfile(image, BytesIO(profile), ImageCms.createProfile("sRGB"))
    colors = image.getcolors(image.width * image.height)
    for target, minimum in [((82, 96, 212), 1000), ((78, 205, 196), 400)]:
        count = sum(n for n, rgb in colors if all(abs(a - b) < 8 for a, b in zip(rgb, target)))
        if count < minimum:
            return False
    return True
