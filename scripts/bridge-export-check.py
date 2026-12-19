#!/usr/bin/env python3
"""Drives `aeroedits --mcp-stdio` as an agent would: handshake, tool list, `create` from a
recording, `export`, `export_status`. Called by bridge-export-check.sh with a running
`aeroedits serve`.

    bridge-export-check.py <aeroedits binary> <recording.aero> <work dir>
"""
import json
import subprocess
import sys

binary, recording, work = sys.argv[1:4]
bridge = subprocess.Popen(
    [binary, "--mcp-stdio"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
)
next_id = 0


def call(method, params=None):
    global next_id
    next_id += 1
    message = {"jsonrpc": "2.0", "id": next_id, "method": method}
    if params is not None:
        message["params"] = params
    bridge.stdin.write(json.dumps(message) + "\n")
    bridge.stdin.flush()
    while True:
        line = bridge.stdout.readline()
        if not line:
            sys.exit(f"the bridge closed during {method}")
        reply = json.loads(line)
        if reply.get("id") == next_id:
            if "error" in reply:
                sys.exit(f"{method}: {reply['error']}")
            return reply["result"]


def tool(name, arguments):
    result = call("tools/call", {"name": name, "arguments": arguments})
    text = "\n".join(c.get("text", "") for c in result.get("content", []))
    print(f"--- {name}\n{text.strip()}")
    if result.get("isError"):
        sys.exit(f"{name} failed")
    return text


hello = call(
    "initialize",
    {
        "protocolVersion": "2025-06-18",
        "capabilities": {},
        "clientInfo": {"name": "bridge-export-check", "version": "1"},
    },
)
print("server:", hello.get("serverInfo"))
bridge.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
bridge.stdin.flush()
tools = [t["name"] for t in call("tools/list")["tools"]]
print(f"{len(tools)} tools")
for needed in ("create", "status", "export", "export_status"):
    if needed not in tools:
        sys.exit(f"the tool list has no {needed}")
tool("create", {"name": "Bridge check", "location": work, "recording": recording})
tool("status", {})
out = f"{work}/bridge-check.mp4"
tool("export", {"destination": out})
tool("export_status", {})
print("EXPORTED=" + out)
bridge.stdin.close()
bridge.wait(timeout=30)
