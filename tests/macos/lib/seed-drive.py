#!/usr/bin/env python3
"""Seed one file with real content through the drive-owner socket.

Same operations the desktop backend forwards (capture-parent, submit,
lookup, observe) — no new protocol, no test-only path. The mutation
commits through the owner's single queue and the terminal answer
decides: only a Committed outcome followed by a non-empty freshness
judgment counts as seeded.

Usage: seed-drive.py <drive-dir>
Prints FRESH=1 and exits 0 when the drive serves non-empty data,
FRESH=0 and exits 1 otherwise (caller keeps its first-run shots).
"""

import json
import socket
import struct
import sys


def recvall(stream, count):
    chunks = []
    while count > 0:
        piece = stream.recv(count)
        if not piece:
            raise RuntimeError("socket closed mid-frame")
        chunks.append(piece)
        count -= len(piece)
    return b"".join(chunks)


def rpc(stream, ident, op, params):
    request = json.dumps({"v": 2, "id": ident, "op": op, "params": params}).encode()
    stream.sendall(struct.pack(">I", len(request)) + request)
    (length,) = struct.unpack(">I", recvall(stream, 4))
    return json.loads(recvall(stream, length))


def main():
    drive_dir = sys.argv[1]
    stream = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    stream.settimeout(60)
    stream.connect(drive_dir + "/owner.sock")

    token = rpc(stream, 1, "capture-parent", {"path": ""})
    try:
        parent = token["result"]["ok"]["ParentToken"]["token"]
    except KeyError:
        print("capture-parent refused: %s" % json.dumps(token))
        print("FRESH=0")
        return 1

    created = rpc(
        stream,
        2,
        "submit",
        {"kind": {"CreateFile": {"path": "welcome.txt", "parent": parent}}},
    )
    try:
        identity = created["result"]["ok"]["Submitted"]["outcome"]["Created"]
    except KeyError:
        print("create refused: %s" % json.dumps(created))
        print("FRESH=0")
        return 1

    looked = rpc(stream, 3, "lookup", {"path": "welcome.txt"})
    try:
        file_node = looked["result"]["ok"]["Lookup"]["node"]["File"]
    except KeyError:
        print("lookup refused: %s" % json.dumps(looked))
        print("FRESH=0")
        return 1
    entry_token = file_node["identity"]
    base = {
        "size": file_node["size"],
        "executable": file_node["executable"],
        "chunks": file_node["chunks"],
    }

    committed = rpc(
        stream,
        4,
        "submit",
        {
            "kind": {
                "CommitFile": {
                    "path": "welcome.txt",
                    "base": base,
                    "executable": False,
                    "content_hex": b"hello from the screenshot leg\n".hex(),
                    "expected_identity": entry_token,
                }
            }
        },
    )
    try:
        committed["result"]["ok"]["Submitted"]["outcome"]["Committed"]
    except KeyError:
        print("commit refused: %s" % json.dumps(committed))
        print("FRESH=0")
        return 1

    observed = rpc(stream, 5, "observe", None)
    try:
        observed["result"]["ok"]["Observe"]["status"]
    except KeyError:
        print("observe refused: %s" % json.dumps(observed))
        print("FRESH=0")
        return 1

    fresh = rpc(stream, 6, "freshness", None)
    try:
        state = fresh["result"]["ok"]["Freshness"]["freshness"]["state"]
    except KeyError:
        print("freshness refused: %s" % json.dumps(fresh))
        print("FRESH=0")
        return 1
    print("freshness: %s" % json.dumps(state))
    fresh = state == "FreshNonEmpty"
    print("FRESH=%d" % (1 if fresh else 0))
    return 0 if fresh else 1


if __name__ == "__main__":
    sys.exit(main())
