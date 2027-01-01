#!/usr/bin/env python3
"""Fake localhost ADB sync. Does not boot Android."""
from __future__ import annotations

import os
import stat
import tempfile
import unittest
from pathlib import Path

import sync_vm_apps


class SyncVmAppsTest(unittest.TestCase):
    def test_serial_is_localhost(self):
        os.environ["GW_ADB_PORT"] = "5555"
        self.assertEqual(sync_vm_apps.serial(), "127.0.0.1:5555")

    def test_lists_only_apk_files(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "one.apk").write_bytes(b"apk")
            (root / "note.txt").write_text("no")
            (root / "Two.APK").write_bytes(b"apk")
            names = [path.name for path in sync_vm_apps.apk_paths(root)]
            self.assertEqual(names, ["Two.APK", "one.apk"])

    def test_installs_each_apk_on_localhost(self):
        if os.name == "nt":
            self.skipTest("the fake adb is a POSIX script")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            apps = root / "apps"
            apps.mkdir()
            (apps / "demo.apk").write_bytes(b"apk")
            log = root / "adb.log"
            fake = root / "adb"
            fake.write_text(
                "#!/bin/sh\n"
                f"printf '%s\\n' \"$*\" >> '{log}'\n"
                "case \"$*\" in\n"
                "  *get-state*) echo device ;;\n"
                "  *boot_completed*) echo 1 ;;\n"
                "esac\n"
                "exit 0\n"
            )
            fake.chmod(fake.stat().st_mode | stat.S_IEXEC)
            env = os.environ.copy()
            env["PATH"] = f"{root}:{env.get('PATH', '')}"
            env["AGENTFONE_APPS"] = str(apps)
            env["AGENTFONE_SYNC_TIMEOUT"] = "5"
            env["GW_ADB_PORT"] = "5555"
            # The helper imports adb from PATH at call time.
            old = os.environ.copy()
            os.environ.update(env)
            try:
                sync_vm_apps.main()
            finally:
                os.environ.clear()
                os.environ.update(old)
            text = log.read_text()
            self.assertIn("connect 127.0.0.1:5555", text)
            self.assertIn("-s 127.0.0.1:5555 install -r", text)
            self.assertIn("demo.apk", text)
            self.assertNotIn("0.0.0.0", text)


if __name__ == "__main__":
    unittest.main()
