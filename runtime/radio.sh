#!/bin/bash
# Build the network and location fixtures, then check the lite radio path.
set -eu
cd "$(dirname "$0")"
if [ -z "${FRAMEWORK:-}" ]; then
    echo "radio fixtures skipped: FRAMEWORK is unset"
    exit 0
fi
bash xml.sh net net.apk
bash xml.sh loc loc.apk
python3 - <<'PY'
import json, os, subprocess, threading, time
from http.server import BaseHTTPRequestHandler, HTTPServer

class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = b"hello"
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)
    def log_message(self, *_args):
        return

server = HTTPServer(("127.0.0.1", 8765), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()

framework = os.environ["FRAMEWORK"]
binary = os.environ.get("PHONE_RUNTIME", "target/debug/phone-runtime")
state = os.path.join(os.environ.get("TMPDIR", "/tmp"), "agentfone-radio-test")
os.makedirs(state, exist_ok=True)
open(os.path.join(state, "network"), "w").write("off\n")
env = os.environ.copy()
env["AGENTFONE_STATE"] = state

def session(apk, flags):
    proc = subprocess.Popen(
        [binary, "--mcp", *flags, framework, apk],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env,
    )
    ident = 0
    def call(name, arguments=None):
        nonlocal ident
        ident += 1
        req = {"jsonrpc": "2.0", "id": ident, "method": "tools/call", "params": {
            "name": name, "arguments": arguments or {},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
            },
        }}
        proc.stdin.write(json.dumps(req) + "\n")
        proc.stdin.flush()
        reply = json.loads(proc.stdout.readline())
        result = reply["result"]
        if result.get("isError"):
            raise SystemExit(result)
        return result.get("structuredContent", result)
    return proc, call

def texts(dump):
    found = []
    def walk(node):
        if node.get("text"):
            found.append(node["text"])
        for child in node.get("children") or []:
            walk(child)
    for root in dump["roots"]:
        walk(root)
    return found

proc, call = session("target/net.apk", [])
call("stop_app")
call("launch_app", {"package": "dev.lab.net"})
offline = texts(call("dump_ui"))
if not any("offline" in text for text in offline):
    raise SystemExit(f"expected offline, got {offline}")
effects = call("explain_last_action")
logs = " ".join(effects.get("logs") or effects.get("effects", {}).get("logs") or [])
if "offline" not in logs or "GET" not in logs:
    raise SystemExit(f"network call missing from effects: {effects}")
call("set_network", {"state": "on"})
call("stop_app")
call("launch_app", {"package": "dev.lab.net"})
online = texts(call("dump_ui"))
if not any("hello" in text for text in online):
    raise SystemExit(f"expected hello, got {online}")
proc.kill()

proc, call = session("target/loc.apk", [])
call("set_location", {"lat": -6.2088, "lon": 106.8456, "accuracy": 5})
shown = texts(call("dump_ui"))
if not any("-6.2088" in text and "106.8456" in text for text in shown):
    raise SystemExit(f"expected Jakarta fix, got {shown}")
route = os.path.abspath("route.gpx")
call("stop_app")
call("play_route", {"file": route, "speed": 1})
call("launch_app", {"package": "dev.lab.loc"})
first = texts(call("dump_ui"))
call("stop_app")
call("launch_app", {"package": "dev.lab.loc"})
second = texts(call("dump_ui"))
if not any("-6.2" in text for text in first) or not any("-6.21" in text for text in second):
    raise SystemExit(f"route did not advance: {first} then {second}")
call("clear_location")
proc.kill()

# Deterministic replay: record once, then serve the tape with the server stopped.
open(os.path.join(state, "network"), "w").write("on\n")
tape = os.path.join(state, "net-tape.bin")
if os.path.exists(tape):
    os.remove(tape)
proc, call = session("target/net.apk", ["--deterministic", "--seed", "3"])
call("set_network", {"state": "on"})
call("stop_app")
call("launch_app", {"package": "dev.lab.net"})
recorded = texts(call("dump_ui"))
call("rewind", {"step": 0})
call("stop_app")
call("launch_app", {"package": "dev.lab.net"})
rewound = texts(call("dump_ui"))
proc.kill()
server.shutdown()
time.sleep(0.2)
proc, call = session("target/net.apk", ["--deterministic", "--seed", "3"])
call("set_network", {"state": "on"})
call("stop_app")
call("launch_app", {"package": "dev.lab.net"})
replayed = texts(call("dump_ui"))
proc.kill()
if (
    not any("hello" in text for text in recorded)
    or not any("hello" in text for text in rewound)
    or not any("hello" in text for text in replayed)
):
    raise SystemExit(f"replay failed: {recorded} then {rewound} then {replayed}")
print("radio fixtures passed")
PY
