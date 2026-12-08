#!/usr/bin/env python3
"""Writes the Info.plist of PuLinTo.app.

    python3 -I info_plist.py VERSION > Info.plist
"""

import plistlib
import re
import sys

BUNDLE_ID = "ru.pulinto.app"
EXECUTABLE = "pulintod"
MIN_MACOS = "10.15"


def build(version):
    """The Info.plist as bytes. `version` is the workspace version, e.g. 1.0.1."""
    if not re.fullmatch(r"\d+\.\d+\.\d+([-+][0-9A-Za-z.]+)?", version):
        raise ValueError(f"not a version: {version!r}")
    # CFBundleVersion must be dotted numbers only: drop a pre-release suffix.
    numeric = re.match(r"\d+\.\d+\.\d+", version).group(0)
    info = {
        "CFBundleDevelopmentRegion": "en",
        # The languages of the menu: AppKit's own words (the About panel's
        # "Version") follow the system language among these.
        "CFBundleLocalizations": ["en", "ru", "it"],
        "CFBundleExecutable": EXECUTABLE,
        "CFBundleIconFile": "AppIcon",
        "CFBundleIdentifier": BUNDLE_ID,
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "PuLinTo",
        "CFBundleDisplayName": "PuLinTo",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": numeric,
        "LSMinimumSystemVersion": MIN_MACOS,
        # A menu bar app: no Dock icon, no main window.
        "LSUIElement": True,
        "NSHighResolutionCapable": True,
    }
    return plistlib.dumps(info, fmt=plistlib.FMT_XML)


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: info_plist.py VERSION")
    try:
        sys.stdout.buffer.write(build(sys.argv[1]))
    except ValueError as error:
        sys.exit(str(error))
