"""Run with python tools/save/test_save_guard.py on Windows. Uses temporary fixtures."""
import argparse
import msvcrt
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from unittest.mock import patch

from desktop_input import apply_settings
from save_guard import Guard, USER_SETTINGS, inventory, main, multiplayer_value, require_match, verified


def invoke(*args):
    with patch.object(sys, "argv", ["save_guard.py", *args]):
        main()


def rehearse(backup_id):
    """Exercise the CLI on a disposable copy with an idle, isolated test environment."""
    live = Path(os.environ["APPDATA"]) / "HelloGames" / "NMS"
    vault = Path(os.environ["LOCALAPPDATA"]) / "NMSPhotoSaveGuard"
    source = Guard(live, vault).package(backup_id)
    expected = verified(source)
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp).resolve()
        roaming, local = root / "roaming", root / "local"
        cloned = roaming / "HelloGames" / "NMS"
        local.mkdir()
        shutil.copytree(source / "files", cloned)
        settings = root / "settings.mxml"
        shutil.copyfile(USER_SETTINGS, settings)
        bindings = USER_SETTINGS.with_name("TKGAMESETTINGS.MXML")
        shutil.copyfile(bindings, root / bindings.name)
        settings_before = settings.read_bytes()
        with patch.dict(os.environ, APPDATA=str(roaming), LOCALAPPDATA=str(local)), \
             patch("save_guard.USER_SETTINGS", settings), \
             patch("save_guard.subprocess.check_output", return_value='"System","4"'):
            copy_vault = local / "NMSPhotoSaveGuard"
            invoke("backup")
            package, = copy_vault.glob("*/manifest.json")
            copied_id = package.parent.name
            invoke("verify", copied_id)
            invoke("isolate", copied_id)
            invoke("desktop-input")
            invoke("desktop-input")
            if multiplayer_value(settings.read_bytes()) != "false":
                raise ValueError("Multiplayer remained enabled.")
            if inventory(cloned):
                raise ValueError("The test save directory was not empty after isolation.")
            sample = cloned / "st_test" / "save.hg"
            sample.parent.mkdir()
            sample.write_bytes(b"baseline")
            invoke("checkpoint")
            sample.write_bytes(b"later")
            invoke("reset")
            if sample.read_bytes() != b"baseline":
                raise ValueError("Reset failed to restore the test scene.")
            invoke("restore")
            if settings.read_bytes() != settings_before:
                raise ValueError("Settings file was not restored.")
            if (root / bindings.name).read_bytes() != bindings.read_bytes():
                raise ValueError("Keyboard and mouse bindings were not restored.")
            invoke("verify", copied_id)
            invoke("recover-copy", copied_id)
            recovered, = copy_vault.glob("recovered-*")
            require_match(recovered, expected)
            require_match(cloned, expected)
            if (copy_vault / "active.json").exists():
                raise ValueError("Test session remained open.")
    print("CLI rehearsal passed on copies of the backup and settings. Idle processes simulated.")


class SaveProtection(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        root = Path(temporary.name)
        self.settings = root / "settings.mxml"
        self.settings.write_bytes(b'<Data template="GcUserSettingsData"><Property name="Multiplayer" value="true" /></Data>')
        redirect = patch("save_guard.USER_SETTINGS", self.settings)
        redirect.start()
        self.addCleanup(redirect.stop)
        self.live = root / "NMS"
        self.vault = root / "backups"
        self.vault.mkdir()
        profile = self.live / "st_fixture"
        profile.mkdir(parents=True)
        (profile / "save.hg").write_bytes(b"game")
        (profile / "accountdata.hg").write_bytes(b"shared")
        (profile / "empty").mkdir()
        self.guard = Guard(self.live, self.vault)
        self.expected = inventory(self.live)
        self.name = self.guard.backup()

    def start(self):
        self.guard.isolate(self.name, "on")
        self.assertEqual({}, inventory(self.live))

    def test_lifecycle(self):
        self.start()
        self.assertEqual(multiplayer_value(self.settings.read_bytes()), "false")
        slot = self.live / "test.hg"
        slot.write_bytes(b"baseline")
        self.guard.checkpoint()
        slot.write_bytes(b"experiment")
        self.guard.reset()
        self.assertEqual(b"baseline", slot.read_bytes())
        _, session, _ = self.guard.session()
        self.guard.restore()
        self.assertEqual(multiplayer_value(self.settings.read_bytes()), "true")
        self.assertEqual(inventory(self.live), self.expected)
        self.assertEqual({p.read_bytes() for p in session.glob("test-*/test.hg")},
                         {b"baseline", b"experiment"})

    def test_desktop_input_restore_retry(self):
        original = self.settings.read_bytes().replace(b"</Data>",
            b'<Property name="CustomBindingsPC" /><Property name="InstantUIInputs" value="false" /></Data>')
        self.settings.write_bytes(original)
        bindings = self.settings.with_name("TKGAMESETTINGS.MXML")
        bindings.write_bytes(b"original bindings")
        self.start()
        _, session, _ = self.guard.session()
        for _ in range(2):
            apply_settings(session, self.settings)
        self.assertEqual(self.settings.read_bytes().count(b'MouseWheelDown'), 1)
        bindings.write_bytes(b"game migration")
        complete = self.guard.restore_multiplayer
        def interrupt():
            complete()
            raise OSError("interrupted after Multiplayer restoration")
        with patch.object(self.guard, "restore_multiplayer", side_effect=interrupt), self.assertRaises(OSError):
            self.guard.restore()
        self.guard.restore()
        self.assertEqual(self.settings.read_bytes(), original)
        self.assertEqual(bindings.read_bytes(), b"original bindings")

    def test_reuse_completed_checkpoint_in_new_isolation(self):
        self.start()
        slot = self.live / "save.hg"
        slot.write_bytes(b"test scene")
        self.guard.checkpoint()
        _, previous, _ = self.guard.session()
        self.guard.restore()
        with self.assertRaises(OSError):
            self.guard.reset(previous.name)
        self.start()
        self.guard.reset(previous.name)
        self.assertEqual(slot.read_bytes(), b"test scene")
        slot.write_bytes(b"new experiment")
        archived = previous / "baseline" / "files" / "save.hg"
        self.assertEqual(archived.read_bytes(), b"test scene")
        archived.write_bytes(b"damaged")
        with self.assertRaises(ValueError):
            self.guard.reset(previous.name)
        self.assertEqual(slot.read_bytes(), b"new experiment")
        self.guard.restore()
        require_match(self.live, self.expected)

    def test_changed_live_data_prevents_isolation(self):
        (self.live / "new.hg").write_bytes(b"new progress")
        with self.assertRaises(ValueError):
            self.guard.isolate(self.name, "on")
        self.assertFalse(self.guard.active.exists())
        self.assertTrue((self.live / "new.hg").exists())

    def test_multiplayer_preserves_other_settings_and_previous_value(self):
        for original in ("true", "false"):
            with self.subTest(original=original):
                content = (f'<Data template="GcUserSettingsData"><Property name="Multiplayer" value="{original}" />'
                           '<Property name="Other" value="one" /></Data>').encode()
                self.settings.write_bytes(content)
                self.guard.multiplayer_off()
                self.guard.multiplayer_off()
                self.settings.write_bytes(self.settings.read_bytes().replace(b'"one"', b'"two"'))
                self.guard.restore_multiplayer()
                self.assertEqual(self.settings.read_bytes(), content.replace(b'"one"', b'"two"'))

    def test_corrupt_backup_prevents_restore(self):
        self.start()
        _, session, backup = self.guard.session()
        (backup / "files/st_fixture/save.hg").write_bytes(b"oops")
        with self.assertRaises(ValueError):
            self.guard.restore()
        self.assertEqual(self.expected, inventory(session / "original"))
        self.assertTrue(self.guard.active.exists())

    def test_interruption_between_restore_renames(self):
        self.start()
        _, session, _ = self.guard.session()
        self.live.rename(session / "test-interrupted")
        self.guard.restore()
        self.assertEqual(self.expected, inventory(self.live))

    def test_interruption_before_journal_closure(self):
        self.start()
        _, session, backup = self.guard.session()
        self.live.rename(session / "test-interrupted")
        (session / "original").rename(self.live)
        self.guard.restore()
        self.assertEqual(verified(backup), inventory(self.live))
        self.assertFalse(self.guard.active.exists())

    def test_cli_guard_conditions(self):
        # All subprocess results in this test are simulated. No host state changes.
        root = self.live.parent
        local = root / "local"
        local.mkdir()
        vault = local / "NMSPhotoSaveGuard"
        self.vault.rename(vault)
        target = root / "roaming/HelloGames/NMS"
        target.parent.mkdir(parents=True)
        self.live.rename(target)
        args = ["isolate", self.name]
        with patch.dict(os.environ, APPDATA=str(root / "roaming"), LOCALAPPDATA=str(local)):
            for process in ["steam.exe", "NMS.exe"]:
                with patch("save_guard.subprocess.check_output", return_value=f'"{process}","42"'), \
                     self.assertRaises(ValueError):
                    invoke(*args)
            with (vault / "guard.lock").open("r+b") as lock:
                msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
                with self.assertRaises(OSError):
                    invoke("status")
        self.assertFalse((vault / "active.json").exists())
        require_match(target, self.expected)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--rehearse", metavar="BACKUP_ID")
    options, other = parser.parse_known_args()
    if options.rehearse:
        rehearse(options.rehearse)
    else:
        unittest.main(argv=[sys.argv[0], *other], buffer=True)
