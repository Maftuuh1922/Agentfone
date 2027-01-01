#!/usr/bin/env python3
"""MCP server for the VM phone. Talks only to ADB on 127.0.0.1."""
from __future__ import annotations

import base64
import json
import os
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

PORT = os.environ.get("GW_ADB_PORT", "5555")
SERIAL = f"127.0.0.1:{PORT}"
if not re.fullmatch(r"[0-9]+", PORT) or not (1 <= int(PORT) <= 65535):
    raise SystemExit("GW_ADB_PORT must be a TCP port")

TOOLS = [
    "list_apps",
    "launch_app",
    "dump_ui",
    "screenshot",
    "tap",
    "type_text",
    "press_key",
    "swipe",
    "scroll",
    "long_press",
    "phone_start",
    "phone_stop",
    "phone_status",
    "phone_reset",
    "snapshot_save",
    "snapshot_restore",
    "install_apk",
    "uninstall_app",
    "stop_app",
    "reload",
    "logs",
    "logcat",
    "shell",
    "reset",
    "tap_element",
    "wait_for",
    "build_and_run",
]

SHELL_OK = re.compile(
    r"^(getprop( [A-Za-z0-9._]+)?|getenforce|pm list packages( -3)?|"
    r"dumpsys (activity|window)( activities)?|settings get (system|secure|global) [A-Za-z0-9._]+|"
    r"wm size)$"
)
SAFE_TEXT = re.compile(r"^[ -~]*$")
KEYS = {
    "back": "KEYCODE_BACK",
    "home": "KEYCODE_HOME",
    "enter": "KEYCODE_ENTER",
    "backspace": "KEYCODE_DEL",
}


def adb(args, timeout=30, binary=False):
    cmd = ["adb", "-s", SERIAL, *args]
    proc = subprocess.run(cmd, capture_output=True, timeout=timeout)
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", "replace").strip() or proc.stdout.decode("utf-8", "replace").strip()
        raise RuntimeError(err or "adb failed")
    if binary:
        return proc.stdout
    return proc.stdout.decode("utf-8", "replace").replace("\r", "")


def connect():
    subprocess.run(["adb", "connect", SERIAL], capture_output=True, timeout=15)


def shell(command, timeout=30):
    return adb(["shell", command], timeout=timeout)


def foreground():
    text = shell("dumpsys activity activities")
    match = re.search(r"topResumedActivity=ActivityRecord\{[^ ]+ [^ ]+ ([^/ ]+)/", text)
    if not match:
        match = re.search(r"mResumedActivity: ActivityRecord\{[^ ]+ [^ ]+ ([^/ ]+)/", text)
    return match.group(1) if match else None


def parse_bounds(raw):
    nums = [int(n) for n in re.findall(r"-?\d+", raw or "")]
    if len(nums) != 4:
        return {"x": 0, "y": 0, "width": 0, "height": 0}
    x1, y1, x2, y2 = nums
    return {"x": x1, "y": y1, "width": max(0, x2 - x1), "height": max(0, y2 - y1)}


def node_json(elem):
    bounds = parse_bounds(elem.attrib.get("bounds"))
    view = {
        "class": elem.attrib.get("class", ""),
        "id": elem.attrib.get("resource-id") or None,
        "text": elem.attrib.get("text") or elem.attrib.get("content-desc") or "",
        "bounds": bounds,
        "clickable": elem.attrib.get("clickable") == "true",
        "long_clickable": elem.attrib.get("long-clickable") == "true",
        "scrollable": elem.attrib.get("scrollable") == "true",
        "enabled": elem.attrib.get("enabled") != "false",
        "focused": elem.attrib.get("focused") == "true",
        "children": [node_json(child) for child in list(elem)],
    }
    return view


def dump_tree():
    xml = shell("uiautomator dump /dev/tty", timeout=40)
    start = xml.find("<hierarchy")
    if start < 0:
        raise RuntimeError("uiautomator dump returned no hierarchy")
    root = ET.fromstring(xml[start:])
    return {
        "foreground": foreground(),
        "roots": [node_json(child) for child in list(root)],
    }


def walk(views):
    for view in views:
        yield view
        yield from walk(view.get("children") or [])


def find_view(tree, ident=None, text=None):
    hits = []
    for view in walk(tree.get("roots") or []):
        if ident and view.get("id") == ident:
            hits.append(view)
        elif text and view.get("text") == text:
            hits.append(view)
    if len(hits) != 1:
        raise RuntimeError("view is missing or not unique")
    return hits[0]


def center(view):
    b = view["bounds"]
    return b["x"] + b["width"] // 2, b["y"] + b["height"] // 2


def ui_diff(before, after):
    def key(view):
        return (view.get("id"), view.get("text"), view.get("class"))

    old = {key(v) for v in walk(before.get("roots") or [])}
    new = {key(v) for v in walk(after.get("roots") or [])}
    return {
        "appeared": [{"id": i, "text": t, "class": c} for i, t, c in sorted(new - old)],
        "disappeared": [{"id": i, "text": t, "class": c} for i, t, c in sorted(old - new)],
    }


def recent_logs():
    try:
        return shell("logcat -d -t 80", timeout=20)
    except RuntimeError as err:
        return str(err)


def with_effects(action):
    before = dump_tree()
    result = action()
    after = dump_tree()
    if not isinstance(result, dict):
        result = {"ok": True}
    result["effects"] = {"ui_diff": ui_diff(before, after), "logs": recent_logs()}
    return result


def call(name, args):
    args = args or {}
    if name == "list_apps":
        connect()
        lines = shell("pm list packages -3").splitlines()
        apps = []
        for line in lines:
            if line.startswith("package:"):
                package = line.split(":", 1)[1].strip()
                apps.append({"package": package, "label": package})
        return {"apps": apps, "foreground": foreground()}
    if name == "launch_app":
        package = args["package"]
        if not re.fullmatch(r"[A-Za-z0-9._]+", package):
            raise RuntimeError("package name rejected")
        shell(f"monkey -p {package} -c android.intent.category.LAUNCHER 1")
        return {"foreground": foreground()}
    if name == "dump_ui":
        return dump_tree()
    if name == "screenshot":
        png = adb(["exec-out", "screencap", "-p"], binary=True, timeout=40)
        return {"png_base64": base64.b64encode(png).decode("ascii")}
    if name == "tap":
        return with_effects(lambda: shell(f"input tap {int(args['x'])} {int(args['y'])}") or {"target": None})
    if name == "type_text":
        text = args.get("text", "")
        if not SAFE_TEXT.fullmatch(text):
            raise RuntimeError("type_text accepts printable ASCII only")
        escaped = text.replace(" ", "%s").replace("'", "")
        return with_effects(lambda: shell(f"input text {escaped}") or {"focused": None})
    if name == "press_key":
        key = KEYS.get(args.get("key"))
        if not key:
            raise RuntimeError("unknown key")
        return with_effects(lambda: shell(f"input keyevent {key}") or {"foreground": foreground(), "focused": None})
    if name == "swipe":
        duration = int(args.get("duration_ms", 300))
        cmd = (
            f"input swipe {int(args['x1'])} {int(args['y1'])} "
            f"{int(args['x2'])} {int(args['y2'])} {duration}"
        )
        return with_effects(lambda: shell(cmd) or {"foreground": foreground()})
    if name == "scroll":
        direction = args["direction"]
        amount = int(args["amount"])
        x = int(args.get("x", 180))
        y = int(args.get("y", 320))
        dx = {"left": amount, "right": -amount}.get(direction, 0)
        dy = {"up": amount, "down": -amount}.get(direction, 0)
        if direction not in ("up", "down", "left", "right"):
            raise RuntimeError("unknown direction")
        cmd = f"input swipe {x} {y} {x + dx} {y + dy} 300"
        return with_effects(lambda: shell(cmd) or {"scrolled": amount, "remaining": 0})
    if name == "long_press":
        duration = int(args.get("duration_ms", 500))
        if duration < 400:
            raise RuntimeError("duration_ms must be at least 400")
        if "id" in args:
            x, y = center(find_view(dump_tree(), ident=args["id"]))
        else:
            x, y = int(args["x"]), int(args["y"])
        cmd = f"input swipe {x} {y} {x} {y} {duration}"
        return with_effects(lambda: shell(cmd) or {"target": None, "handled": False})
    if name == "phone_status":
        connect()
        state = "offline"
        try:
            boot = shell("getprop sys.boot_completed").strip()
            state = "ready" if boot == "1" else "booting"
        except RuntimeError:
            state = "offline"
        return {"engine": "vm", "state": state, "foreground": foreground() if state == "ready" else None, "serial": SERIAL}
    if name == "phone_start":
        engine = args.get("engine", "vm")
        if engine not in ("vm", "auto"):
            raise RuntimeError("this server starts the VM engine")
        connect()
        return call("phone_status", {})
    if name in ("phone_stop", "reset", "phone_reset"):
        shell("reboot -p")
        return {"stopped": True}
    if name == "snapshot_save":
        raise RuntimeError("VM snapshots are not available on this host yet")
    if name == "snapshot_restore":
        raise RuntimeError("VM snapshots are not available on this host yet")
    if name == "install_apk":
        path = args["path"]
        if not path.endswith(".apk") or not os.path.isfile(path):
            raise RuntimeError("install_apk needs an existing .apk")
        connect()
        adb(["install", "-r", path], timeout=120)
        return {"installed": path}
    if name == "uninstall_app":
        package = args["package"]
        if not re.fullmatch(r"[A-Za-z0-9._]+", package):
            raise RuntimeError("package name rejected")
        shell(f"pm uninstall {package}")
        return {"uninstalled": package}
    if name == "stop_app":
        shell("input keyevent KEYCODE_HOME")
        return {"foreground": foreground()}
    if name == "reload":
        package = foreground()
        if not package:
            raise RuntimeError("no app is open")
        shell(f"am force-stop {package}")
        shell(f"monkey -p {package} -c android.intent.category.LAUNCHER 1")
        return {"foreground": foreground()}
    if name in ("logs", "logcat"):
        return {"logs": recent_logs()}
    if name == "shell":
        command = args.get("command", "")
        if not SHELL_OK.fullmatch(command):
            raise RuntimeError("shell command is not on the allow list")
        return {"output": shell(command)}
    if name == "tap_element":
        view = find_view(dump_tree(), ident=args.get("id"), text=args.get("text"))
        x, y = center(view)
        return call("tap", {"x": x, "y": y})
    if name == "wait_for":
        timeout = int(args.get("timeout_ms", 1000)) / 1000
        deadline = time.time() + timeout
        last = None
        while time.time() <= deadline:
            try:
                return find_view(dump_tree(), ident=args.get("id"), text=args.get("text"))
            except RuntimeError as err:
                last = err
                time.sleep(0.2)
        raise RuntimeError(str(last) if last else "wait_for timed out")
    if name == "build_and_run":
        project = args["project"]
        gradlew = os.path.join(project, "gradlew")
        if not os.path.isfile(gradlew):
            raise RuntimeError("project has no gradlew")
        proc = subprocess.run([gradlew, "assembleDebug"], cwd=project, capture_output=True, text=True)
        if proc.returncode != 0:
            raise RuntimeError(proc.stdout + proc.stderr)
        apk = None
        for root, _dirs, files in os.walk(os.path.join(project, "app", "build", "outputs", "apk")):
            for filename in files:
                if filename.endswith(".apk") and "debug" in root:
                    apk = os.path.join(root, filename)
        if not apk:
            raise RuntimeError("assembleDebug produced no APK")
        call("install_apk", {"path": apk})
        return {"apk": apk}
    raise RuntimeError(f"unknown tool {name}")


def tool_list():
    return [{"name": name, "description": name, "inputSchema": {"type": "object"}} for name in TOOLS]


def reply(msg_id, result=None, error=None):
    body = {"jsonrpc": "2.0", "id": msg_id}
    if error is not None:
        body["error"] = error
    else:
        body["result"] = result
    sys.stdout.write(json.dumps(body) + "\n")
    sys.stdout.flush()


def handle(message):
    method = message.get("method")
    msg_id = message.get("id")
    if method == "initialize":
        reply(msg_id, {
            "protocolVersion": "2025-06-18",
            "capabilities": {"tools": {}},
            "serverInfo": {"name": "agentfone-vm", "version": "0.1.0"},
        })
        return
    if method == "notifications/initialized" or msg_id is None:
        return
    if method == "tools/list":
        reply(msg_id, {"tools": tool_list()})
        return
    if method == "tools/call":
        params = message.get("params") or {}
        try:
            result = call(params.get("name"), params.get("arguments") or {})
            reply(msg_id, {"content": [{"type": "text", "text": json.dumps(result)}], "structuredContent": result})
        except Exception as err:
            reply(msg_id, {"content": [{"type": "text", "text": str(err)}], "isError": True})
        return
    if method == "ping":
        reply(msg_id, {})
        return
    reply(msg_id, error={"code": -32601, "message": "method not found"})


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            reply(None, error={"code": -32700, "message": "parse error"})
            continue
        handle(message)


if __name__ == "__main__":
    main()
