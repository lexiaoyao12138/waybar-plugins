#!/usr/bin/env python3
"""Update shared popup lifecycle and shadows; restart only the panels daemon."""
from pathlib import Path
import datetime
import json
import sys
import shutil
import time
import deploy_quota_popup as deployment

deployment.SERVICES = ("omarchy-waybar.service",)
ROOT = deployment.ROOT
USER_DIR = deployment.USER_DIR
STATE = USER_DIR / ".local/state/omarchy-waybar/popup-shadows"


def deploy():
    deployment.ctl("is-active", deployment.SERVICES[0])
    deployment.run(["make", "-j4"], cwd=ROOT)
    backup = STATE / datetime.datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    backup.mkdir(parents=True)
    share = USER_DIR / ".local/share/omarchy-waybar"
    mappings = [(ROOT / "build/omarchy-waybar", USER_DIR / ".local/bin/omarchy-waybar")]
    for name in ("Main.qml", "QuotaPopup.qml", "qs/Commons/Style.qml", "qs/Ui/qmldir",
                 "qs/Ui/KeyboardPanel.qml", "qs/Ui/PopupShadow.qml", "qs/Ui/popup-shadow.png"):
        mappings.append((ROOT / "qml" / name, share / "qml" / name))
    entries = []
    for index, (_, target) in enumerate(mappings):
        entry = {"path": str(target), "backup": f"file-{index}", "existed": target.exists()}
        if target.exists():
            shutil.copy2(target, backup / entry["backup"])
        entries.append(entry)
    (backup / "files.json").write_text(json.dumps(entries, indent=2) + "\n")
    try:
        for source, target in mappings:
            deployment.replace_file(source, target)
        deployment.ctl("restart", deployment.SERVICES[0])
        time.sleep(2)
        deployment.ctl("is-active", deployment.SERVICES[0])
        pid = deployment.ctl("show", deployment.SERVICES[0], "--property=MainPID", "--value").stdout.strip()
        if not pid or Path("/proc", pid, "exe").resolve() != mappings[0][1]:
            raise RuntimeError("Panels daemon is not running the installed binary")
        (STATE / "latest").write_text(str(backup) + "\n")
        print("Installed shared popup lifecycle and cached shadows. Backup:", backup)
        print("Rollback: python3", Path(__file__).resolve(), "rollback", backup)
    except BaseException:
        deployment.restore(backup)
        raise


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "rollback":
        deployment.restore(Path(sys.argv[2]) if len(sys.argv) > 2 else Path((STATE / "latest").read_text().strip()))
    else:
        deploy()
