"""Locate the Ableton Live installation and the User Library."""

from __future__ import annotations

import os
import re
import xml.etree.ElementTree as ET
from pathlib import Path


def _version_key(name: str):
    return tuple(int(n) for n in re.findall(r"\d+", name))


def find_live_app() -> Path:
    """Newest Live 12 app, or $AUTO_SAMPLE_LIVE_APP."""
    env = os.environ.get("AUTO_SAMPLE_LIVE_APP")
    if env:
        return Path(env)
    apps = sorted(Path("/Applications").glob("Ableton Live 12*.app"), key=lambda p: p.name)
    if not apps:
        raise FileNotFoundError(
            "no encuentro Ableton Live 12 en /Applications "
            "(define AUTO_SAMPLE_LIVE_APP con la ruta de la app)")
    return apps[-1]


def core_library(app: Path) -> Path:
    return app / "Contents" / "App-Resources" / "Core Library"


def builtin_devices(app: Path) -> Path:
    return app / "Contents" / "App-Resources" / "Builtin" / "Devices"


def find_user_library() -> Path:
    """User Library from the newest Live preferences, else the default."""
    env = os.environ.get("AUTO_SAMPLE_USER_LIBRARY")
    if env:
        return Path(env).expanduser()
    prefs = Path.home() / "Library" / "Preferences" / "Ableton"
    cfgs = sorted(prefs.glob("Live */Library.cfg"), key=lambda p: _version_key(p.parent.name))
    for cfg in reversed(cfgs):
        try:
            root = ET.parse(cfg).getroot()
        except ET.ParseError:
            continue
        proj = root.find(".//UserLibrary/LibraryProject")
        if proj is None:
            continue
        path = proj.find("ProjectPath")
        name = proj.find("ProjectName")
        if path is not None and name is not None and path.get("Value"):
            lib = Path(path.get("Value")) / name.get("Value")
            if lib.is_dir():
                return lib
    return Path.home() / "Music" / "Ableton" / "User Library"
