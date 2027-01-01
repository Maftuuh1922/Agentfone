#!/usr/bin/env python3
import json
import os
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SERVER = ROOT / "scripts" / "vm_mcp.py"


class VmMcpTests(unittest.TestCase):
    def setUp(self):
        if os.name == "nt":
            self.skipTest("fake adb helper is a POSIX script")
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        bindir = Path(self.tmp.name)
        adb = bindir / "adb"
        adb.write_text(
            "#!/bin/sh\n"
            "echo \"$@\" >> \"$ADB_LOG\"\n"
            "case \"$*\" in\n"
            "  *'shell getprop sys.boot_completed'*) echo 1 ;;\n"
            "  *'shell dumpsys activity activities'*) echo 'topResumedActivity=ActivityRecord{u0 com.android.launcher3/.Launcher t1}' ;;\n"
            "  *'shell pm list packages -3'*) echo 'package:dev.example' ;;\n"
            "  *'shell uiautomator dump /dev/tty'*) echo '<hierarchy><node class=\"android.widget.TextView\" resource-id=\"title\" text=\"Halo\" bounds=\"[0,0][10,10]\" clickable=\"false\" long-clickable=\"false\" scrollable=\"false\" enabled=\"true\" focused=\"false\"/></hierarchy>' ;;\n"
            "  *'shell logcat -d -t 80'*) echo 'I Example: ready' ;;\n"
            "  *) echo ok ;;\n"
            "esac\n"
        )
        adb.chmod(adb.stat().st_mode | stat.S_IEXEC)
        self.env = os.environ.copy()
        self.env["PATH"] = f"{bindir}:{self.env.get('PATH', '')}"
        self.env["ADB_LOG"] = str(bindir / "adb.log")
        self.env["GW_ADB_PORT"] = "5555"

    def rpc(self, *messages):
        payload = "".join(json.dumps(message) + "\n" for message in messages)
        proc = subprocess.run(
            ["python3", str(SERVER)],
            input=payload,
            text=True,
            capture_output=True,
            env=self.env,
            check=True,
        )
        return [json.loads(line) for line in proc.stdout.splitlines() if line.strip()]

    def test_lists_shared_tool_names(self):
        replies = self.rpc(
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
        )
        names = [tool["name"] for tool in replies[1]["result"]["tools"]]
        for name in (
            "list_apps",
            "launch_app",
            "type_text",
            "press_key",
            "dump_ui",
            "screenshot",
            "tap",
            "swipe",
            "scroll",
            "long_press",
            "install_apk",
            "logcat",
            "shell",
            "reset",
        ):
            self.assertIn(name, names)

    def test_adb_stays_on_localhost(self):
        self.rpc(
            {"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "list_apps", "arguments": {}}},
        )
        log = Path(self.env["ADB_LOG"]).read_text()
        self.assertIn("127.0.0.1:5555", log)
        self.assertNotIn("0.0.0.0", log)

    def test_shell_rejects_unlisted_commands(self):
        replies = self.rpc(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {"name": "shell", "arguments": {"command": "rm -rf /"}},
            }
        )
        self.assertTrue(replies[0]["result"]["isError"])


if __name__ == "__main__":
    unittest.main()
