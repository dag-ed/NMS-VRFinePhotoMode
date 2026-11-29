"""Check GPU images against pinhole geometry or the stock game's emulated mono frustum."""
import argparse
from math import ceil, sqrt
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image, ImageChops, ImageDraw


def check_image(path, size, camera_x, frustum=None):
    w, h = size
    fx = fy = h * sqrt(3) / 2  # 60 degree vertical FOV, square pixels
    ox, oy = w / 2, h / 2
    if frustum is not None:
        left, right, bottom, top, near, _ = frustum
        fx, fy = w * near / (right - left), h * near / (top - bottom)
        ox, oy = -w * left / (right - left), h * top / (top - bottom)
    expected = Image.new("RGB", size)
    draw = ImageDraw.Draw(expected)
    # Paint in visible depth order, independently of the shader's submission order.
    for x, y, z, half, color in [(0, 0, 8, .65, "red"), (0, 0, 3, .32, "blue"),
                                  (.55, .9, 4, .12, "lime")]:
        sx, sy = fx / z, fy / z
        cx, cy = ox + (x - camera_x) * sx, oy - y * sy
        x0, y0, x1, y1 = (ceil(edge - .5) for edge in
                          (cx-half*sx, cy-half*sy, cx+half*sx, cy+half*sy))
        if x0 < x1 and y0 < y1:
            draw.rectangle((x0, y0, x1-1, y1-1), fill=color)
    with Image.open(path) as image:
        assert image.format == "PNG" and image.size == size, path
        assert image.convert("RGBA").getchannel("A").getextrema() == (255, 255), path
        assert ImageChops.difference(image.convert("RGB"), expected).getbbox() is None, path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("camera_check", type=Path)
    parser.add_argument("--game-exe", type=Path, help="Compare to the local 7.14 projection code")
    options = parser.parse_args()
    exe = options.camera_check.resolve()
    game = None
    if options.game_exe:
        sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "research"))
        from check_game_paths import check_mono_frustum, load_game_exe
        game = load_game_exe(options.game_exe)
    with tempfile.TemporaryDirectory() as temp:
        base = Path(temp)
        for w, h in [(1920, 1080), (3840, 2160), (1080, 1920), (2048, 2048),
                     (1537, 997), (1, 1), (1, 300)]:
            directory = base / "撮影" / f"{w}x{h}"
            args = [] if (w, h) == (1920, 1080) else [str(w), str(h)]
            subprocess.run([exe, directory, *args], check=True)
            frustum = check_mono_frustum(game, w, h) if game is not None else None
            check_image(directory / "center.png", (w, h), 0, frustum)
            check_image(directory / "moved.png", (w, h), .9, frustum)
        for w in ("0", "-1", "12.5", "4294967296", "400000"):
            result = subprocess.run([exe, base / "invalid", w, "8"], capture_output=True)
            assert result.returncode != 0 and not (base / "invalid").exists(), w
        blocked = base / "blocked"
        (blocked / "center.png").mkdir(parents=True)
        result = subprocess.run([exe, blocked, "16", "16"], capture_output=True)
        assert result.returncode != 0 and list(blocked.iterdir()) == [blocked / "center.png"]
    print("Verified 14 PNGs, 5 rejected dimensions and a failed PNG write.")
    if game is not None:
        print("All 14 GPU images matched pixel bounds from the 7.14 mono frustum.")


if __name__ == "__main__":
    main()
