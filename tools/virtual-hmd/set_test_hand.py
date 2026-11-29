"""Set a pose or pulse a button on the private SteamVR photo test controllers."""
import argparse
import os
from pathlib import Path
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    legacy = Path(__file__).resolve().parents[1] / "build/vr-null-714/hands.txt"
    parser.add_argument("--state-file", type=Path,
                        default=Path(os.environ.get("NMS_PHOTO_TEST_HANDS") or legacy),
                        help="State file for this isolated SteamVR session")
    parser.add_argument("side", choices=["left", "right", "head"])
    parser.add_argument("--position", nargs=3, type=float)
    parser.add_argument("--angles", nargs=3, type=float, metavar=("YAW", "PITCH", "ROLL"))
    parser.add_argument("--press", choices=["trigger", "grip", "first", "second", "stick"])
    parser.add_argument("--joystick", nargs=2, type=float)
    parser.add_argument("--seconds", type=float, default=0.45)
    args = parser.parse_args()
    path = args.state_file
    hands = [line.split() for line in path.read_text().splitlines()]
    if len(hands) == 2:
        hands.append(["0"]*6)
    if args.side == "head" and (args.press or args.joystick):
        parser.error("The headset accepts only a position and angles")
    hand = hands[{"left":0,"right":1,"head":2}[args.side]]
    def write():
        temp = path.with_suffix(".tmp")
        temp.write_text("\n".join(" ".join(row) for row in hands) + "\n", encoding="ascii")
        temp.replace(path)
    if args.position:
        hand[:3] = map(str, args.position)
    if args.angles:
        hand[3:6] = map(str, args.angles)
    if args.joystick:
        hand[8:10] = map(str, args.joystick)
    if args.press:
        index = dict(trigger=6, grip=7, first=10, second=11, stick=12)[args.press]
        hand[index] = "1"
    write()
    if args.press or args.joystick:
        try:
            time.sleep(args.seconds)
        finally:
            if args.press:
                hand[index] = "0"
            hand[8:10] = ["0", "0"]
            write()


if __name__ == "__main__":
    main()
