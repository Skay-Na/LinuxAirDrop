#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
python3 - <<'PY'
import os, subprocess, tempfile
from pathlib import Path

with tempfile.TemporaryDirectory() as tmp:
    for user in ["alice", "测试 User"]:
        home = Path(tmp) / user
        env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(home/"config"), XDG_DATA_HOME=str(home/"data"))
        for _ in range(2):
            subprocess.run(["python3", "scripts/install.py"], env=env, check=True)
        desktop = home/"data/applications/ubuntu-airdrop.desktop"
        subprocess.run(["desktop-file-validate", desktop], check=True)
        prefix = home/".local/lib/linux-airdrop"
        binary = prefix/"bin/linux-airdrop"
        assert os.access(binary, os.X_OK)
        assert f'Exec="{binary}" --activate' in desktop.read_text()
        unit = (home/"config/systemd/user/ubuntu-airdrop.service").read_text()
        assert f'ExecStart="{binary}"' in unit.replace("%h", str(home))
        for state in ["on", "off"]:
            assert (prefix/f"icons/airdrop-{state}.svg").is_file()
PY
