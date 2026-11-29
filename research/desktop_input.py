"""Configure mouse-only desktop photo tests in an isolated NMS save session."""
import os
from pathlib import Path
import tempfile
import xml.etree.ElementTree as ET


def replace_file(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
        pending = Path(stream.name)
    try:
        pending.write_bytes(data)
        os.replace(pending, path)
        if path.read_bytes() != data:
            raise OSError(f"Verification failed for {path}")
    finally:
        pending.unlink(missing_ok=True)


def restore_settings(session, user_settings):
    saved = session / "desktop-settings"
    if not saved.exists():
        return
    for path in [user_settings.with_name("TKGAMESETTINGS.MXML"), user_settings]:
        replace_file(path, (saved / path.name).read_bytes())
    # Retain originals. A retry after Multiplayer restoration must skip this step.
    saved.rename(session / "desktop-settings-restored")
    print("Original test-session input settings restored.")


def apply_settings(session, user_settings):
    saved = session / "desktop-settings"
    paths = [user_settings.with_name("TKGAMESETTINGS.MXML"), user_settings]
    root = ET.parse(user_settings).getroot()
    mapping = root.find("./Property[@name='CustomBindingsPC']")
    if mapping is None or root.get("template") != "GcUserSettingsData":
        raise ValueError("Unexpected PC binding format")
    for entry in list(mapping):
        fields = {p.get("name"): p.get("value") for p in entry}
        if fields.get("ActionSet") == "OnFootControls" and fields.get("Action") == "Quick_Menu":
            mapping.remove(entry)
    entry = ET.SubElement(mapping, "Property", name="CustomBindingsPC", value="GcInputActionMapping2")
    for name, value in [("ActionSet", "OnFootControls"), ("Action", "Quick_Menu"),
                        ("Button", "MouseWheelDown"), ("Axis", "None")]:
        ET.SubElement(entry, "Property", name=name, value=value)
    for i, entry in enumerate(mapping):
        entry.set("_index", str(i))
    instant = root.find("./Property[@name='InstantUIInputs']")
    if instant is None or instant.get("value") not in ("true", "false"):
        raise ValueError("Unexpected instant-input setting")
    instant.set("value", "true")
    ET.indent(root, space="\t")
    # Publish both originals before modifying either live file.
    if not saved.exists():
        with tempfile.TemporaryDirectory(dir=session) as tmp:
            staged = Path(tmp) / "originals"
            staged.mkdir()
            for path in paths:
                (staged / path.name).write_bytes(path.read_bytes())
            staged.rename(saved)
    replace_file(user_settings, ET.tostring(root, encoding="utf-8", xml_declaration=True))
    print("Quick_Menu mapped to wheel down on foot. Instant UI input enabled.")
