#!/usr/bin/env python3
"""Install the release for the current user without changing a running session."""
import os
import shutil
import tempfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]
home = Path.home()
prefix = home / ".local/lib/linux-airdrop"
binary = prefix / "bin/linux-airdrop"
data = Path(os.environ.get("XDG_DATA_HOME") or home / ".local/share")
config = Path(os.environ.get("XDG_CONFIG_HOME") or home / ".config")
release = Path(os.environ.get("CARGO_TARGET_DIR") or root / "target") / "release/linux-airdrop"


def install(path, content, mode=0o644):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=path.parent) as tmp:
        staged = Path(tmp) / path.name
        if isinstance(content, Path):
            shutil.copyfile(content, staged)
        else:
            staged.write_text(content, encoding="utf-8")
        staged.chmod(mode)
        staged.replace(path)


if any(c in str(home) for c in '\n\r%"\\`$'):
    raise SystemExit("Unsupported character in home directory for Desktop Entry Exec")
desktop = (root / "packaging/ubuntu-airdrop.desktop.in").read_text(encoding="utf-8")
install(binary, release, 0o755)
for svg in (root / "icons").glob("airdrop-*.svg"):
    install(prefix / "icons" / svg.name, svg)
install(config / "systemd/user/ubuntu-airdrop.service", root / "packaging/ubuntu-airdrop.service")
install(data / "applications/ubuntu-airdrop.desktop", desktop.replace("@EXEC@", str(binary)))
