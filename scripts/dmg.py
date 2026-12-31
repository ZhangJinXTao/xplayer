"""Build a drag-to-install image without scripting Finder or activating a window."""
from pathlib import Path
import sys

import dmgbuild

app, image = map(Path, sys.argv[1:])
dmgbuild.build_dmg(str(image), "Xplayer", settings={
    "format": "ULMO",
    "files": [str(app)],
    "symlinks": {"Applications": "/Applications"},
    "icon": str(app / "Contents/Resources/Xplayer.icns"),
    "background": str(image.parent / "install.png"),
    "window_rect": ((170, 140), (568, 330)),
    "icon_locations": {"Xplayer.app": (137, 158), "Applications": (431, 158)},
    "icon_size": 112,
    "text_size": 13,
})
