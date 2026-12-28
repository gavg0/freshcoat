"""Writes how Finder shows the installer: the window's size, the picture behind it and where the two icons stand.

    uv run --with ds_store --with mac_alias window.py <mounted volume>

The volume has the picture in .picture already. window.swift paints around the same places.
"""

import sys
from pathlib import Path

from ds_store import DSStore
from mac_alias import Alias

WIDTH, HEIGHT, TITLE_BAR = 760, 540, 32
PLACES = {"Freshcoat.app": (150, 274), "Applications": (584, 274)}
# For a Finder that shows hidden files. Outside the window they would bring scroll bars, so they stand in its picture, with nothing
# to see and their names on the dark glass: see icons.swift.
# Finder keeps 111 to each side of an icon and 77 above it.
PLACES |= {".VolumeIcon.icns": (430, 335), ".picture": (300, 335)}

# Resolved, or the whole way to the temporary folder ends up in the file.
volume = Path(sys.argv[1]).resolve()
alias = Alias.for_file(str(next((volume / ".picture").glob("*.jpg"))))
alias.volume.posix_path = "/Volumes/Freshcoat"
with DSStore.open(str(volume / ".DS_Store"), "w+") as store:
    store["."]["vSrn"] = ("long", 1)
    store["."]["icvl"] = ("type", b"icnv")
    store["."]["bwsp"] = {
        "WindowBounds": f"{{{{200, 240}}, {{{WIDTH}, {HEIGHT + TITLE_BAR}}}}}",
        "ContainerShowSidebar": False,
        "ShowPathbar": False,
        "ShowSidebar": False,
        "ShowStatusBar": False,
        "ShowTabView": False,
        "ShowToolbar": False,
        "SidebarWidth": 0,
        "PreviewPaneVisibility": False,
    }
    store["."]["icvp"] = {
        "viewOptionsVersion": 1,
        "arrangeBy": "none",
        "backgroundType": 2,
        "backgroundImageAlias": alias.to_bytes(),
        "backgroundColorRed": 1.0,
        "backgroundColorGreen": 1.0,
        "backgroundColorBlue": 1.0,
        "gridOffsetX": 0.0,
        "gridOffsetY": 0.0,
        "gridSpacing": 100.0,
        "iconSize": 136.0,
        "textSize": 13.0,
        "labelOnBottom": True,
        "showIconPreview": True,
        "showItemInfo": False,
    }
    for name, place in PLACES.items():
        store[name]["Iloc"] = place
