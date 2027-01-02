#!/usr/bin/env python3
"""Install every APK in AGENTFONE_APPS through ADB on localhost only."""
from __future__ import annotations

import os
import subprocess
import sys
import time
from pathlib import Path


def serial() -> str:
    port = os.environ.get("GW_ADB_PORT", "5555")
    if not port.isdigit() or not (1 <= int(port) <= 65535):
        raise SystemExit("GW_ADB_PORT must be a TCP port")
    return f"127.0.0.1:{port}"


def adb(args: list[str], timeout: float = 30) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["adb", *args],
        check=False,
        capture_output=True,
        text=True,
        timeout=timeout,
    )


def wait_for_device(deadline: float) -> None:
    target = serial()
    while time.time() < deadline:
        adb(["connect", target], timeout=10)
        state = adb(["-s", target, "get-state"], timeout=10)
        if state.returncode == 0 and state.stdout.strip() == "device":
            boot = adb(["-s", target, "shell", "getprop", "sys.boot_completed"], timeout=10)
            if boot.stdout.strip() == "1":
                return
        time.sleep(2)
    raise SystemExit(f"ADB on {target} did not become ready")


def apk_paths(folder: Path) -> list[Path]:
    if not folder.is_dir():
        return []
    return sorted(path for path in folder.iterdir() if path.is_file() and path.suffix.lower() == ".apk")


def main() -> None:
    folder = Path(os.environ.get("AGENTFONE_APPS", ""))
    if not folder.parts:
        raise SystemExit("AGENTFONE_APPS is not set")
    timeout = float(os.environ.get("AGENTFONE_SYNC_TIMEOUT", "180"))
    wait_for_device(time.time() + timeout)
    target = serial()
    failed = 0
    for apk in apk_paths(folder):
        result = adb(["-s", target, "install", "-r", str(apk)], timeout=120)
        if result.returncode != 0:
            failed += 1
            sys.stderr.write(result.stderr or result.stdout or f"install failed: {apk.name}\n")
        else:
            print(f"installed {apk.name}")
    if failed:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
