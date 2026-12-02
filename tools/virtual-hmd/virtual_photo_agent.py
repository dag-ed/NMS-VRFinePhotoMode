"""JSON-lines observer and operator for an isolated No Man's Sky virtual HMD."""

import argparse
from contextlib import ExitStack
import json
import math
import os
from pathlib import Path
import queue
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
from threading import Thread
from time import monotonic, sleep

from openai_credentials import worker_environment
from pointing import aim_at_pixel, finite, vector
from screen_recognition import STATES, normalized, recognize


TOOLS = Path(__file__).resolve().parent
DEFAULT_MAX_FRAME_AGE = 30.0
POLL_INTERVAL = 0.25
WINDOWS_POWERSHELL = Path(os.environ.get("SystemRoot", "C:/Windows")) / "System32/WindowsPowerShell/v1.0/powershell.exe"


def find_terms(lines, terms):
    matches = {}
    for term in terms:
        text = normalized(term)
        found = next((line for line in lines if text in normalized(line["text"])), None)
        if found is not None:
            matches[term] = found
    return matches


def number(value, minimum, maximum):
    if type(value) not in (int, float) or not minimum <= value <= maximum or not math.isfinite(value):
        raise ValueError(f"expected a finite number from {minimum} to {maximum}")
    return str(value)


def controller_args(request):
    side = request.get("side")
    if side not in ("head", "left", "right"):
        raise ValueError("select head, left or right")
    if request.keys() - {"op", "frame", "expect_state", "side", "aim", "angles", "position", "press", "joystick", "seconds"}:
        raise ValueError("unknown controller argument")
    if "aim" in request and "angles" in request:
        raise ValueError("select aim or angles")
    if side == "head" and request.keys() & {"aim", "press", "joystick", "seconds"}:
        raise ValueError("head motion accepts only position and angles")
    args = [side]
    for name, size, limit in (("aim", 2, 360), ("angles", 3, 360), ("position", 3, 5), ("joystick", 2, 1)):
        if name in request:
            values = request[name]
            if not isinstance(values, list) or len(values) != size:
                raise ValueError(f"{name} needs {size} values")
            args.extend([f"--{name}", *(number(v, -limit, limit) for v in values)])
    if "press" in request:
        button = request["press"]
        if button not in ("trigger", "grip", "first", "second", "stick"):
            raise ValueError("unknown button")
        args.extend(["--press", button])
    if len(args) == 1:
        raise ValueError("no controller action specified")
    if "seconds" in request:
        if not request.keys() & {"press", "joystick"}:
            raise ValueError("seconds requires a button or joystick")
        args.extend(["--seconds", number(request["seconds"], 0.05, 3)])
    return args


class Agent:
    def __init__(self, mirror, ocr, send_input, clock=monotonic, decide=None):
        self.mirror = mirror
        self.ocr = ocr
        self.send_input = send_input
        self.clock = clock
        self.decide = decide
        self.sequence = 0
        self.last_observation = None

    def handle(self, request):
        if not isinstance(request, dict):
            raise ValueError("expected one JSON object per line")
        if request.get("op") == "observe":
            return self.observe(request)
        if request.get("op") == "act":
            return self.act(request)
        if request.get("op") == "point":
            return self.point(request)
        raise ValueError("select observe, act or point")

    def observe(self, request):
        terms = request.get("terms", [])
        if (not isinstance(terms, list) or len(terms) > 20
                or not all(isinstance(term, str) and normalized(term) and len(term) <= 100 for term in terms)):
            raise ValueError("terms must contain at most 20 short nonempty strings")
        timeout = float(number(request.get("timeout", 0), 0, 15))
        self.last_observation = None
        started = self.clock()
        deadline = started + timeout
        while True:
            frame_time = self.clock()
            state = self.mirror.request("capture")
            if not state["active"] or state["dashboard"]:
                screen = "steamvr_dashboard" if state["dashboard"] else "unknown"
                return state | {"frame": None, "screen": {"state": screen, "source": "steamvr"}}
            capture_ms = round((self.clock() - frame_time) * 1000)
            recognized = self.ocr(state.get("image"))
            lines = recognized["lines"]
            matches = find_terms(lines, terms)
            matched = len(matches) == len(set(terms))
            image = state.get("image")
            screen = recognize(lines, image)
            if screen["state"] == "steamvr_dashboard" or matched or self.clock() >= deadline:
                if screen["state"] == "unknown" and self.decide is not None:
                    screen = recognize(lines, image, self.decide)
                finished = self.clock()
                observation = state | {"matches": matches, "matched": matched,
                                       "screen": screen, "lines": lines, "capture_ms": capture_ms,
                                       "ocr_ms": recognized["ocr_ms"], "frame_ms": round((finished - frame_time) * 1000),
                                       "wait_ms": round((finished - started) * 1000)}
                if screen["state"] == "steamvr_dashboard":
                    return observation | {"dashboard": True, "frame": None}
                self.sequence += 1
                observation["frame"] = self.sequence
                self.last_observation = (observation, frame_time)
                return observation
            sleep(max(0, min(POLL_INTERVAL - (self.clock() - frame_time), deadline - self.clock())))

    def require_observation(self, frame):
        if (self.last_observation is None or type(frame) is not int or frame != self.last_observation[0]["frame"]
                or self.clock() - self.last_observation[1] > DEFAULT_MAX_FRAME_AGE):
            raise ValueError("a fresh observation is required")
        return self.last_observation[0]

    def act(self, request):
        observation = self.require_observation(request.get("frame"))
        if "expect_state" in request:
            expected = request["expect_state"]
            if not isinstance(expected, str) or expected not in STATES or expected == "unknown":
                raise ValueError("expect_state must name a known screen")
            if expected != observation["screen"]["state"]:
                raise ValueError("the observed screen does not match expect_state")
        self.send_with_focus(controller_args(request))
        return {"sent": True}

    def point(self, request):
        observation = self.require_observation(request.get("frame"))
        if request.keys() - {"op", "frame", "side", "pixel", "term", "depth_m"}:
            raise ValueError("unknown pointing argument")
        side = request.get("side", "right")
        if side not in ("left", "right"):
            raise ValueError("select left or right")
        depth = request.get("depth_m")
        if not finite(depth) or depth <= 0:
            raise ValueError("depth_m must be a finite positive eye-space depth in meters")
        if ("pixel" in request) == ("term" in request):
            raise ValueError("select exactly one of pixel or term")
        if "term" in request:
            term = request["term"]
            if not isinstance(term, str) or len(term) > 100 or not normalized(term):
                raise ValueError("term must be a short nonempty string")
            label = normalized(term)
            matches = [line for line in observation["lines"] if label in normalized(line["text"])]
            if len(matches) != 1:
                raise ValueError("expected a unique OCR line for term")
            x, y, width, height = vector(matches[0].get("box"), 4)
            pixel = (x + width / 2, y + height / 2)
        else:
            pixel = tuple(vector(request["pixel"], 2))
        geometry = observation.get("pointing")
        if not isinstance(geometry, dict):
            raise ValueError("pointing geometry unavailable; check virtual tracking and the mirror worker build")
        aim = aim_at_pixel(geometry, (observation.get("width"), observation.get("height")), pixel, depth, side)
        self.send_with_focus([side, "--aim", *(str(angle) for angle in aim)])
        return {"sent": True, "pixel": list(pixel), "depth_m": depth, "aim": list(aim)}

    def send_with_focus(self, args):
        self.last_observation = None
        state = self.mirror.request("focus")
        if not state["active"] or state["dashboard"]:
            raise ValueError("game lost focus or the SteamVR dashboard is visible")
        self.send_input(args)


class Worker:
    def __init__(self, command, env=None):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        text=True, encoding="utf-8", env=worker_environment(env))
        self.responses = queue.Queue()
        Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.responses.put(line)
        self.responses.put(None)

    def request(self, value):
        self.process.stdin.write(json.dumps(value, ensure_ascii=False) + "\n")
        self.process.stdin.flush()
        try:
            line = self.responses.get(timeout=6)
        except queue.Empty as exc:
            self.process.terminate()
            raise ValueError("worker timed out") from exc
        if line is None:
            raise ValueError("worker stopped")
        response = json.loads(line)
        if "error" in response:
            raise ValueError(response["error"])
        return response

    def close(self):
        self.process.stdin.close()
        try:
            self.process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.process.terminate()
            self.process.wait()
        self.process.stdout.close()


class Mirror:
    def __init__(self, worker, image):
        self.worker = worker
        self.image = image

    def request(self, operation):
        result = self.worker.request(operation)
        if operation == "capture" and result["active"] and not result["dashboard"]:
            result["image"] = str(self.image)
        return result


def processes():
    script = ("[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)\n"
              "Get-Process -Name NMS,vrserver -ErrorAction SilentlyContinue | "
              "Select-Object ProcessName,Id,Path | ConvertTo-Json -Compress")
    result = subprocess.run([str(WINDOWS_POWERSHELL), "-NoProfile", "-Command", script],
                            capture_output=True, encoding="utf-8", check=True, timeout=6,
                            env=worker_environment())
    items = json.loads(result.stdout or "[]")
    if isinstance(items, dict):
        items = [items]
    return items


def verify_session(registry, game_exe):
    run = registry.resolve(strict=True).parent
    game_exe = game_exe.resolve(strict=True)
    if game_exe.parts[-2:] != ("Binaries", "NMS.exe") or "steamapps" in {part.casefold() for part in game_exe.parts}:
        raise ValueError("use a copied Binaries/NMS.exe outside the Steam library")
    if registry.name != "openvrpaths.vrpath":
        raise ValueError("use the registry produced by Prepare-VirtualPhoto.ps1")
    paths = json.loads(registry.read_text(encoding="utf-8-sig"))
    for field, name in (("config", "config"), ("log", "logs"), ("external_drivers", "photohands")):
        expected = run / name
        if paths.get(field) is None or [Path(p).resolve() for p in paths[field]] != [expected]:
            raise ValueError(f"unexpected isolated SteamVR {field} path")
    settings = json.loads((run / "config/steamvr.vrsettings").read_text(encoding="utf-8-sig"))
    if (settings.get("steamvr", {}).get("forcedDriver") != "photohands"
            or settings.get("driver_vrlink", {}).get("enable") is not False):
        raise ValueError("expected the isolated photohands driver with Steam Link disabled")
    all_processes = processes()
    servers = [p for p in all_processes if p["ProcessName"] == "vrserver"]
    games = [p for p in all_processes if p["ProcessName"] == "NMS"]
    if (len(servers) != 1 or len(games) != 1 or not games[0]["Path"]
            or Path(games[0]["Path"]).resolve() != game_exe):
        raise ValueError("expected the specified virtual test game and one SteamVR server")
    log = (run / "logs/vrserver.txt").read_text(encoding="utf-8", errors="replace")
    start = list(re.finditer(rf"startup with PID={servers[0]['Id']}, config=(.+?), runtime=", log))
    if not start or Path(start[-1][1]).resolve() != run / "config" or "NMSPhotoHmd" not in log[start[-1].start():]:
        raise ValueError("the active SteamVR server did not register this virtual HMD")
    return games[0]["Id"], (run / "hands.txt").resolve(strict=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--language", default="ja")
    parser.add_argument("--decisions", action="store_true", help="send locally unidentified frames to OpenAI Decisions")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--image", type=Path, help="recognize a saved image and exit")
    mode.add_argument("--registry", type=Path, help="run against this prepared virtual HMD")
    parser.add_argument("--game-exe", type=Path, help="isolated NMS executable for live mode")
    parser.add_argument("--mirror", type=Path, help="compiled mirror worker for live mode")
    args = parser.parse_args()
    if args.registry and not (args.game_exe and args.mirror):
        parser.error("live mode requires --game-exe and --mirror")
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    with ExitStack() as stack:
        ocr = Worker([str(WINDOWS_POWERSHELL), "-NoProfile", "-ExecutionPolicy", "RemoteSigned",
                      "-File", str(TOOLS / "Read-VirtualPhotoFrame.ps1"), args.language])
        stack.callback(ocr.close)
        decide = None
        if args.decisions:
            from decisions_client import DecisionsClient
            client = DecisionsClient()
            stack.callback(client.close)
            decide = client.classify
        if args.image:
            image = str(args.image.resolve(strict=True))
            result = ocr.request(image)
            result["screen"] = recognize(result["lines"], image, decide)
            print(json.dumps(result, ensure_ascii=False))
            return
        pid, hands = verify_session(args.registry, args.game_exe)
        artifact_dir = Path(stack.enter_context(TemporaryDirectory(prefix="photo-agent-", dir=args.registry.parent)))
        eye = artifact_dir / "latest.bmp"
        env = os.environ | {"VR_PATHREG_OVERRIDE": str(args.registry.resolve()), "NMS_PHOTO_TEST_HANDS": str(hands)}
        raw_mirror = Worker([str(args.mirror.resolve(strict=True)), str(pid), str(eye.resolve())], env)
        stack.callback(raw_mirror.close)
        agent = Agent(Mirror(raw_mirror, eye), ocr.request,
                      lambda values: subprocess.run([sys.executable, str(TOOLS / "set_test_hand.py"),
                                                     "--state-file", str(hands), *values], check=True,
                                                    stdout=subprocess.DEVNULL, env=worker_environment()),
                      decide=decide)
        for line in sys.stdin:
            try:
                result = agent.handle(json.loads(line))
            except (ValueError, OSError, subprocess.SubprocessError) as exc:
                result = {"error": str(exc)}
            print(json.dumps(result, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
