"""Set a pose or pulse a button on the private SteamVR photo test controllers."""
import argparse
import math
import os
from pathlib import Path
import time


# Both Quest 2 render models used by photo_hands.cpp pitch the tip down by 37.4°.
QUEST_TOUCH_TIP_PITCH = -37.4
AIM_SETTLE_SECONDS = 0.25


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    legacy = Path(__file__).resolve().parents[2] / "build/vr-null-714/hands.txt"
    parser.add_argument("--state-file", type=Path,
                        default=Path(os.environ.get("NMS_PHOTO_TEST_HANDS") or legacy),
                        help="State file for this isolated SteamVR session")
    parser.add_argument("side", choices=["left", "right", "head"])
    parser.add_argument("--position", nargs=3, type=float)
    orientation = parser.add_mutually_exclusive_group()
    orientation.add_argument("--angles", nargs=3, type=float, metavar=("YAW", "PITCH", "ROLL"))
    orientation.add_argument("--aim", nargs=2, type=float, metavar=("YAW", "PITCH"),
                             help="Point the Quest 2 tip in tracking space (degrees, positive left/up)")
    parser.add_argument("--press", choices=["trigger", "grip", "first", "second", "stick"])
    parser.add_argument("--joystick", nargs=2, type=float)
    parser.add_argument("--seconds", type=float, default=0.45)
    args = parser.parse_args()
    if args.side == "head" and (args.aim or args.press or args.joystick):
        parser.error("The headset accepts only a position and raw angles")
    if args.aim and not all(map(math.isfinite, args.aim)):
        parser.error("Aim angles must be finite")
    path = args.state_file
    hands = [line.split() for line in path.read_text().splitlines()]
    if len(hands) == 2:
        hands.append(["0"]*6)
    hand = hands[{"left":0,"right":1,"head":2}[args.side]]
    def write():
        temp = path.with_suffix(".tmp")
        temp.write_text("\n".join(" ".join(row) for row in hands) + "\n", encoding="ascii")
        # The Windows driver can have the current file open while reading a frame.
        for attempt in range(20):
            try:
                temp.replace(path)
                break
            except PermissionError:
                if attempt == 19:
                    raise
                time.sleep(0.01)
    if args.position:
        hand[:3] = map(str, args.position)
    if args.angles:
        hand[3:6] = map(str, args.angles)
    if args.aim:
        yaw, pitch = args.aim
        hand[3:6] = map(str, (yaw, pitch - QUEST_TOUCH_TIP_PITCH, 0))
        if args.press or args.joystick:
            write()
            time.sleep(AIM_SETTLE_SECONDS)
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
