"""Windows Steam NMS save protection. Python 3.11+, standard library only."""
import argparse
import csv
from datetime import datetime, timezone
import hashlib
import json
import msvcrt
import os
from pathlib import Path
import re
import shutil
import stat
import subprocess
import tempfile
import uuid
import xml.etree.ElementTree as ET

from desktop_input import apply_settings, restore_settings


USER_SETTINGS = Path(r"E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\SETTINGS\GCUSERSETTINGSDATA.MXML")


def multiplayer_value(data):
    root = ET.fromstring(data)
    fields = root.findall("./Property[@name='Multiplayer']")
    if root.get("template") != "GcUserSettingsData" or len(fields) != 1:
        raise ValueError("Expected a single Multiplayer setting.")
    value = fields[0].get("value")
    if value not in ("true", "false"):
        raise ValueError("Unknown Multiplayer value.")
    return value


def set_multiplayer(value):
    data = USER_SETTINGS.read_bytes()
    previous = multiplayer_value(data)
    if previous == value:
        return
    # Preserve the game's formatting, UTF-8 BOM, line endings and other fields.
    token = f'<Property name="Multiplayer" value="{previous}"'.encode()
    if data.count(token) != 1:
        raise ValueError("Unrecognized Multiplayer property formatting.")
    updated = data.replace(token, f'<Property name="Multiplayer" value="{value}"'.encode())
    if multiplayer_value(updated) != value:
        raise ValueError("Could not update Multiplayer.")
    with tempfile.NamedTemporaryFile(dir=USER_SETTINGS.parent, delete=False) as stream:
        temp = Path(stream.name)
    try:
        temp.write_bytes(updated)
        if USER_SETTINGS.read_bytes() != data:
            raise ValueError("Settings changed during the operation. Retry after NMS exits.")
        os.replace(temp, USER_SETTINGS)
        if USER_SETTINGS.read_bytes() != updated:
            raise ValueError("Settings verification failed.")
    finally:
        temp.unlink(missing_ok=True)


def identifier():
    return datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ-") + uuid.uuid4().hex[:12]


def plain(path):
    if path.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise ValueError(f"Unexpected linked path: {path}")


def safe_path(path, root):
    if not path.is_absolute() or not path.is_relative_to(root):
        raise ValueError(f"Path outside intended directory: {path}")
    for parent in [*reversed(path.parents), path]:
        if parent.is_relative_to(root) and os.path.lexists(parent):
            plain(parent)


def inventory(root):
    plain(root)
    entries = {}
    def visit(directory):
        for item in directory.iterdir():
            plain(item)
            key = item.relative_to(root).as_posix()
            if item.is_dir():
                entries[key] = None
                visit(item)
            elif item.is_file():
                with item.open("rb") as stream:
                    entries[key] = [os.fstat(stream.fileno()).st_size,
                                    hashlib.file_digest(stream, "sha256").hexdigest()]
            else:
                raise ValueError(f"Unsupported entry: {item}")
    visit(root)
    return entries


def require_match(root, expected):
    if inventory(root) != expected:
        raise ValueError(f"File list, size or SHA-256 differs: {root}")


def write_json(path, value):
    with path.open("x", encoding="utf-8") as stream:
        json.dump(value, stream, ensure_ascii=False, sort_keys=True)
        stream.flush()
        os.fsync(stream.fileno())


def snapshot(source, destination):
    """Publish only after an independent restore and a fresh source scan match."""
    original = inventory(source)
    if not any(value is not None for value in original.values()):
        raise ValueError("Source contains no files.")
    with tempfile.TemporaryDirectory(dir=destination.parent) as work:
        work = Path(work)
        package = work / "snapshot"
        package.mkdir()
        shutil.copytree(source, package / "files", symlinks=True)
        require_match(package / "files", original)
        trial = work / "restore-trial"
        shutil.copytree(package / "files", trial, symlinks=True)
        require_match(trial, original)
        require_match(source, original)
        write_json(package / "manifest.json", original)
        package.rename(destination)
    return original


def verified(package):
    plain(package)
    manifest = package / "manifest.json"
    plain(manifest)
    expected = json.loads(manifest.read_text(encoding="utf-8"))
    require_match(package / "files", expected)
    return expected


def quiet(include_steam=False):
    output = subprocess.check_output(
        ["tasklist.exe", "/fo", "csv", "/nh"], encoding="oem", errors="replace")
    rows = list(csv.reader(output.splitlines()))
    if not any(len(row) >= 2 and row[1].isdigit() for row in rows):
        raise ValueError("Could not read the Windows process list.")
    running = {row[0].lower() for row in rows if row}
    blocked = running & ({"nms.exe", "steam.exe"} if include_steam else {"nms.exe"})
    if blocked:
        raise ValueError("Exit before this operation: " + ", ".join(sorted(blocked)))


class Guard:
    def __init__(self, live, vault):
        self.live, self.vault = live, vault
        safe_path(live, Path(live.anchor))
        safe_path(vault, Path(vault.anchor))
        if live.is_relative_to(vault) or vault.is_relative_to(live):
            raise ValueError("Save folder and backup storage overlap.")
        self.active = vault / "active.json"
        self.multiplayer_record = vault / "multiplayer-before.json"

    def multiplayer_off(self):
        if not self.multiplayer_record.exists():
            previous = multiplayer_value(USER_SETTINGS.read_bytes())
            with tempfile.TemporaryDirectory(dir=self.vault) as directory:
                pending = Path(directory) / "multiplayer.json"
                write_json(pending, {"path": str(USER_SETTINGS), "value": previous})
                pending.rename(self.multiplayer_record)
        self.previous_multiplayer()
        set_multiplayer("false")
        print("Multiplayer verified off.")

    def previous_multiplayer(self):
        plain(self.multiplayer_record)
        record = json.loads(self.multiplayer_record.read_text(encoding="utf-8"))
        if record.get("path") != str(USER_SETTINGS) or record.get("value") not in ("true", "false"):
            raise ValueError("Unexpected saved Multiplayer setting.")
        return record["value"]

    def restore_multiplayer(self):
        if self.multiplayer_record.exists():
            value = self.previous_multiplayer()
            set_multiplayer(value)
            self.multiplayer_record.unlink()
            print("Restored previous Multiplayer setting:", value)

    def package(self, name):
        if not re.fullmatch(r"\d{8}T\d{6}Z-[a-f0-9]{12}", name):
            raise ValueError("Invalid backup ID.")
        return self.vault / name

    def session(self):
        plain(self.active)
        record = json.loads(self.active.read_text(encoding="utf-8"))
        if record["source"] != str(self.live):
            raise ValueError("Different save folder in active session.")
        package = self.package(record["backup"])
        plain(package)
        session = self.package(record["session"])
        plain(session)
        return record, session, package

    def backup(self):
        if self.active.exists():
            raise ValueError("Use checkpoint for a test session.")
        if not any(p.is_dir() for p in self.live.glob("st_*")):
            raise ValueError("Expected a Steam save profile under NMS.")
        name = identifier()
        entries = snapshot(self.live, self.package(name))
        files = [entry for entry in entries.values() if entry is not None]
        print(f"Verified {len(files)} files, {sum(f[0] for f in files)} bytes.")
        print(f"Backup ID: {name}\nBackup directory: {self.package(name)}")
        return name

    def isolate(self, name, cloud_before=None):
        if self.active.exists():
            raise ValueError("An active session exists. Use status or restore.")
        expected = verified(self.package(name))
        require_match(self.live, expected)
        if self.live.stat().st_dev != self.vault.stat().st_dev:
            raise ValueError("Isolation requires a same-volume directory rename.")
        session = self.package(identifier())
        session.mkdir()
        record = dict(source=str(self.live), session=session.name, backup=name,
                      steam_cloud_before=cloud_before)
        pending = session / "active.tmp"
        write_json(pending, record)
        pending.rename(self.active)
        self.multiplayer_off()
        self.live.rename(session / "original")
        self.live.mkdir()
        print("Isolated. The game save directory is empty.")

    def checkpoint(self):
        _, session, _ = self.session()
        plain(session / "original")
        snapshot(self.live, session / "baseline")
        print("Verified test baseline saved.")

    def reset(self, from_session=None):
        _, session, _ = self.session()
        plain(session / "original")
        baseline = session / "baseline"
        if from_session is not None:
            previous = self.package(from_session)
            completed = previous / "completed.json"
            safe_path(completed, self.vault)
            record = json.loads(completed.read_text(encoding="utf-8"))
            if record.get("source") != str(self.live) or record.get("session") != from_session:
                raise ValueError("Checkpoint belongs to a different session or save folder.")
            baseline = previous / "baseline"
        expected = verified(baseline)
        stage = session / ("reset-" + identifier())
        shutil.copytree(baseline / "files", stage, symlinks=True)
        require_match(stage, expected)
        if self.live.exists():
            safe_path(self.live, self.live.parent)
            self.live.rename(session / ("test-" + identifier()))
        stage.rename(self.live)
        require_match(self.live, expected)
        print("Restored the test baseline. Previous test files retained.")

    def restore(self):
        record, session, package = self.session()
        expected = verified(package)
        original = session / "original"
        if original.exists():
            require_match(original, expected)
            if self.live.exists():
                safe_path(self.live, self.live.parent)
                self.live.rename(session / ("test-" + identifier()))
            original.rename(self.live)
        # Also covers interruption before the initial rename or after the return.
        require_match(self.live, expected)
        restore_settings(session, USER_SETTINGS)
        self.restore_multiplayer()
        self.active.rename(session / "completed.json")
        print("Original save files verified. Test files and backup retained.")
        if record.get("steam_cloud_before"):
            print("Previous NMS Steam Cloud setting:", record["steam_cloud_before"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    for action in ("backup", "status", "checkpoint", "restore", "multiplayer-off", "restore-multiplayer",
                   "desktop-input"):
        sub.add_parser(action)
    sub.add_parser("reset").add_argument("--from-session", metavar="SESSION_ID",
                                         help="Use the checkpoint from a completed test session.")
    sub.add_parser("verify").add_argument("backup_id")
    sub.add_parser("recover-copy").add_argument("backup_id")
    isolate = sub.add_parser("isolate")
    isolate.add_argument("backup_id")
    isolate.add_argument("--steam-cloud-before", choices=["on", "off"],
                         help="Record the prior setting if Steam Cloud was temporarily changed.")
    isolate.add_argument("--confirmed-cloud-off", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    live = Path(os.environ["APPDATA"]) / "HelloGames" / "NMS"
    vault = Path(os.environ["LOCALAPPDATA"]) / "NMSPhotoSaveGuard"
    guard = Guard(live, vault)
    vault.mkdir(exist_ok=True)
    lock = vault / "guard.lock"
    safe_path(lock, vault)
    with lock.open("a+b") as stream:
        stream.seek(0)
        msvcrt.locking(stream.fileno(), msvcrt.LK_NBLCK, 1)
        if args.action == "status":
            print("Backup storage:", vault)
            print("Session:", guard.session()[0] if guard.active.exists() else "inactive")
            print("Configured Multiplayer:", multiplayer_value(USER_SETTINGS.read_bytes()))
            if guard.multiplayer_record.exists():
                print("Multiplayer before testing:", guard.previous_multiplayer())
        elif args.action == "verify":
            entries = verified(guard.package(args.backup_id))
            print("Backup verified:", sum(v is not None for v in entries.values()), "files")
            if not guard.active.exists():
                quiet()
                require_match(live, entries)
                print("Live save matches this backup.")
        elif args.action == "backup":
            quiet()
            guard.backup()
        elif args.action == "recover-copy":
            package = guard.package(args.backup_id)
            expected = verified(package)
            restored = vault / ("recovered-" + identifier())
            with tempfile.TemporaryDirectory(dir=vault) as temp:
                stage = Path(temp) / "files"
                shutil.copytree(package / "files", stage, symlinks=True)
                require_match(stage, expected)
                stage.rename(restored)
            print("Verified recovery copy:", restored)
        elif args.action == "isolate":
            quiet(include_steam=True)
            guard.isolate(args.backup_id, args.steam_cloud_before)
        elif args.action == "multiplayer-off":
            quiet()
            guard.multiplayer_off()
        elif args.action == "desktop-input":
            quiet()
            _, session, _ = guard.session()
            if not (session / "original").is_dir() or not guard.multiplayer_record.exists():
                raise ValueError("Finish isolation before configuring desktop input.")
            guard.previous_multiplayer()
            if multiplayer_value(USER_SETTINGS.read_bytes()) != "false":
                raise ValueError("The isolated session requires Multiplayer off.")
            apply_settings(session, USER_SETTINGS)
        elif args.action == "restore-multiplayer":
            quiet()
            if guard.active.exists():
                raise ValueError("Use restore to return the active test session.")
            guard.restore_multiplayer()
        elif args.action == "reset":
            quiet(include_steam=True)
            guard.reset(args.from_session)
        else:
            quiet(include_steam=True)
            getattr(guard, args.action)()


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, ET.ParseError, subprocess.SubprocessError) as exc:
        raise SystemExit(str(exc))
