#!/usr/bin/env python3
"""Install the shared quota popup and the local Waybar image hover integration."""
from pathlib import Path
import datetime
import json
import os
import shutil
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parent.parent
USER_DIR = Path.home()
WAYBAR = ROOT.parent / "waybar-lexiaoyao"
STATE = USER_DIR / ".local/state/omarchy-waybar/quota-popup"
SERVICES = ("omarchy-waybar.service", "omarchy-waybar-niri.service")


def run(args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def ctl(*args):
    return run(["systemctl", "--user", *args], capture_output=True, text=True)


def replace_file(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    temp = destination.with_name(destination.name + ".quota-new")
    shutil.copy2(source, temp)
    os.replace(temp, destination)


def restore(backup):
    for entry in json.loads((backup / "files.json").read_text()):
        destination = Path(entry["path"])
        saved = backup / entry["backup"]
        if entry["existed"]:
            replace_file(saved, destination)
        else:
            destination.unlink(missing_ok=True)
    for service in SERVICES:
        ctl("restart", service)
    print("Restored:", backup, flush=True)


def deploy():
    for service in SERVICES:
        ctl("is-active", service)
    patch = ROOT / "integrations/waybar-image-hover.patch"
    applied = subprocess.run(["git", "apply", "--reverse", "--check", str(patch)],
                             cwd=WAYBAR / "upstream", capture_output=True).returncode == 0
    if not applied:
        run(["git", "apply", "--check", str(patch)], cwd=WAYBAR / "upstream")
    # Parse before changing any files; preserve all unrelated module settings.
    config_path = USER_DIR / ".config/waybar/config.jsonc"
    config = json.loads(config_path.read_text())
    desired = json.loads((ROOT / "waybar/config.jsonc").read_text())
    for module in ("image#codex", "image#antigravity-gemini"):
        for key in ("tooltip", "on-mouse-enter", "on-mouse-leave"):
            config[module][key] = desired[module][key]

    backup = STATE / datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    backup.mkdir(parents=True)
    share = USER_DIR / ".local/share/omarchy-waybar"
    mappings = [
        (ROOT / "build/omarchy-waybar", USER_DIR / ".local/bin/omarchy-waybar"),
        (WAYBAR / "build/waybar", USER_DIR / ".local/bin/waybar-lexiaoyao"),
        (ROOT / "qml/Main.qml", share / "qml/Main.qml"),
        (ROOT / "qml/QuotaPopup.qml", share / "qml/QuotaPopup.qml"),
        (ROOT / "qml/qs/Commons/Style.qml", share / "qml/qs/Commons/Style.qml"),
        (ROOT / "qml/qs/Ui/qmldir", share / "qml/qs/Ui/qmldir"),
        (ROOT / "qml/qs/Ui/KeyboardPanel.qml", share / "qml/qs/Ui/KeyboardPanel.qml"),
        (ROOT / "qml/qs/Ui/PopupShadow.qml", share / "qml/qs/Ui/PopupShadow.qml"),
    ]
    targets = [destination for _, destination in mappings]
    targets += [config_path, WAYBAR / "upstream/src/modules/image.cpp"]
    entries = []
    for index, path in enumerate(targets):
        entry = {"path": str(path), "backup": f"file-{index}", "existed": path.exists()}
        if entry["existed"]:
            shutil.copy2(path, backup / entry["backup"])
        entries.append(entry)
    (backup / "files.json").write_text(json.dumps(entries, indent=2) + "\n")
    try:
        if not applied:
            run(["git", "apply", str(patch)], cwd=WAYBAR / "upstream")
        print("Building Waybar hover integration...", flush=True)
        run(["ninja", "-C", "build", "-j4"], cwd=WAYBAR)
        run(["qmake6", "omarchy-waybar.pro"], cwd=ROOT)
        run(["make", "-j4"], cwd=ROOT)
        for source, destination in mappings:
            replace_file(source, destination)
        config_temp = backup / "config-new.jsonc"
        config_temp.write_text(json.dumps(config, ensure_ascii=False, indent=2) + "\n")
        replace_file(config_temp, config_path)
        for service in SERVICES:
            ctl("restart", service)
        time.sleep(2)
        for service, binary in zip(SERVICES, (mappings[0][1], mappings[1][1])):
            ctl("is-active", service)
            pid = ctl("show", service, "--property=MainPID", "--value").stdout.strip()
            if not pid or Path("/proc", pid, "exe").resolve() != binary:
                raise RuntimeError(f"{service} is not running the installed binary")
        (STATE / "latest").write_text(str(backup) + "\n")
        print("Installed shared quota popups. Backup:", backup, flush=True)
        print("Rollback: python3", Path(__file__).resolve(), "rollback", backup, flush=True)
    except BaseException:
        restore(backup)
        raise


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "rollback":
        restore(Path(sys.argv[2]) if len(sys.argv) > 2 else Path((STATE / "latest").read_text().strip()))
    else:
        deploy()
