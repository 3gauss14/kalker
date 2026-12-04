#!/bin/sh
set -eu

python3 - "$(dirname "$0")/node_modules/@capacitor/android/capacitor" <<'PYTHON'
from pathlib import Path
import sys
import xml.etree.ElementTree as ET

root = Path(sys.argv[1])


def remove_lines(path, *markers):
    lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
    path.write_text("".join(line for line in lines if not any(marker in line for marker in markers)),
                    encoding="utf-8")


remove_lines(root / "build.gradle", "playServices", "firebase")
java = root / "src/main/java/com/getcapacitor"
for relative in ("plugin/Geolocation.java", "plugin/PushNotifications.java",
                 "CapacitorFirebaseMessagingService.java"):
    (java / relative).unlink(missing_ok=True)
remove_lines(java / "Bridge.java", "Geolocation", "PushNotifications")

path = root / "src/main/AndroidManifest.xml"
namespace = "http://schemas.android.com/apk/res/android"
ET.register_namespace("android", namespace)
manifest = ET.parse(path)
android_name = f"{{{namespace}}}name"
for parent in manifest.iter():
    for element in list(parent):
        name = element.get(android_name, "")
        if name in {
            "firebase_messaging_auto_init_enabled",
            "android.permission.WAKE_LOCK",
            "android.permission.RECEIVE_BOOT_COMPLETED",
        } or name.startswith("com.google.firebase") or name.endswith("CapacitorFirebaseMessagingService"):
            parent.remove(element)
manifest.write(path, encoding="utf-8", xml_declaration=True)
PYTHON
