#!/usr/bin/env python3
# tests/convergence/owner-socket.py — minimal owner-interface client for the
# pause E2E leg. Speaks the real socket framing (u32 big-endian length
# prefix plus JSON, docs/contracts/owner-interface.md) with stdlib only,
# so the leg drives the actual owner operation instead of a seam.
#
# Usage: owner-socket.py <op> <drive-dir> [args...]
#   pause | resume            -> prints "paused=true|false"
#   liveness                  -> prints "paused=<bool> passes=<n>"
#   submit-mkdir <path>       -> prints "submitted" (mkdir needs no token)
#   submit-file <path> <hex>  -> prints "submitted" (create plus content
#                                commit; the hex rides argv so no shell
#                                quoting touches the bytes)
#   lookup-file <path>        -> prints "present" (exit 0); a missing path
#                                is a refusal (non-zero), so poll_until
#                                loops on absence and passes on presence
#   pending                   -> prints still-owed announcements (queued minus
#                                delivered: the outbox sets are insert-only,
#                                so the queued total never drains)
#   delivered                 -> prints announcements_delivered
# Any refusal or transport break exits non-zero: a broken connection is
# unconfirmed, never a status the leg may read as an answer.
"""Owner-socket client for the pause E2E leg (test-only)."""

import json
import socket
import struct
import sys

FRAME_CEILING = 96 * 1024 * 1024
WIRE_VERSION = 2


def die(msg):
    print("owner-socket: {}".format(msg), file=sys.stderr)
    sys.exit(1)


def recvall(conn, count):
    buf = b""
    while len(buf) < count:
        chunk = conn.recv(count - len(buf))
        if not chunk:
            die("connection broke before a terminal answer (unconfirmed)")
        buf += chunk
    return buf


def transact(sock_path, op, params, req_id):
    req = json.dumps({"v": WIRE_VERSION, "id": req_id, "op": op, "params": params}).encode()
    try:
        conn = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        conn.settimeout(120)
        conn.connect(sock_path)
    except OSError as exc:
        die("cannot reach owner at {}: {}".format(sock_path, exc))
    with conn:
        conn.sendall(struct.pack(">I", len(req)) + req)
        (length,) = struct.unpack(">I", recvall(conn, 4))
        if length > FRAME_CEILING:
            die("frame past the ceiling (unconfirmed)")
        return json.loads(recvall(conn, length))


def unwrap_ok(response, op):
    result = response.get("result", {})
    if "err" in result:
        err = result["err"]
        die("{} refused: {}: {}".format(op, err.get("code"), err.get("message")))
    if "ok" not in result:
        die("{} answered without a terminal verdict: {}".format(op, response))
    return result["ok"]


def main(argv):
    if len(argv) < 3:
        die("usage: owner-socket.py <op> <drive-dir> [args...]")
    op, drive = argv[1], argv[2]
    sock = drive.rstrip("/") + "/owner.sock"
    req_id = 101

    if op in ("pause", "resume"):
        ok = unwrap_ok(transact(sock, op, None, req_id), op)
        try:
            print("paused={}".format("true" if ok["Paused"]["paused"] else "false"))
        except (KeyError, TypeError):
            die("{} answered without a pause verdict".format(op))
    elif op == "liveness":
        ok = unwrap_ok(transact(sock, "liveness", None, req_id), op)
        try:
            live = ok["Liveness"]["liveness"]
            print("paused={} passes={}".format(
                "true" if live["paused"] else "false", int(live["passes"])))
        except (KeyError, TypeError):
            die("liveness answered without a liveness body")
    elif op == "submit-mkdir":
        if len(argv) != 4:
            die("usage: owner-socket.py submit-mkdir <drive-dir> <path>")
        ok = unwrap_ok(
            transact(sock, "submit", {"kind": {"Mkdir": {"path": argv[3]}}}, req_id), op)
        if "Submitted" not in ok:
            die("submit answered without a submission verdict")
        print("submitted")
    elif op == "submit-file":
        if len(argv) != 5:
            die("usage: owner-socket.py submit-file <drive-dir> <path> <content-hex>")
        path, content_hex = argv[3], argv[4]
        try:
            content_bytes = bytes.fromhex(content_hex)
        except ValueError:
            die("submit-file content is not hex")
        # Fix-and-retry like the shell: a concurrent fetch can move
        # the root between capture-parent and submit, voiding the
        # token with StaleParent. Re-capture from the new root and
        # try again; a persistent refusal is a real failure.
        committed_outcome = None
        for _ in range(5):
            parent = unwrap_ok(
                transact(sock, "capture-parent", {"path": ""}, req_id), op)
            try:
                token = parent["ParentToken"]["token"]
            except (KeyError, TypeError):
                die("capture-parent answered without a parent token")
            created = transact(
                sock, "submit",
                {"kind": {"CreateFile": {"path": path, "parent": token}}},
                req_id + 1)
            result = created.get("result", {})
            if isinstance(result.get("err"), dict) and result["err"].get("code") == "StaleParent":
                req_id += 10
                continue
            ok = unwrap_ok(created, op)
            try:
                ok["Submitted"]["outcome"]["Created"]
            except (KeyError, TypeError):
                die("create answered without a creation verdict")
            break
        else:
            die("create kept hitting a moving root (StaleParent)")
        looked = unwrap_ok(
            transact(sock, "lookup", {"path": path}, req_id + 2), op)
        try:
            node = looked["Lookup"]["node"]["File"]
        except (KeyError, TypeError):
            die("lookup answered without a file node")
        committed = unwrap_ok(
            transact(sock, "submit",
                     {"kind": {"CommitFile": {
                         "path": path,
                         "base": {"size": node["size"],
                                  "executable": node["executable"],
                                  "chunks": node["chunks"]},
                         "executable": False,
                         "content_hex": content_hex,
                         "expected_identity": node["identity"]}}},
                     req_id + 3), op)
        try:
            committed["Submitted"]["outcome"]["Committed"]
        except (KeyError, TypeError):
            die("commit answered without a commit verdict")
        print("submitted")
    elif op == "lookup-file":
        if len(argv) != 4:
            die("usage: owner-socket.py lookup-file <drive-dir> <path>")
        looked = unwrap_ok(
            transact(sock, "lookup", {"path": argv[3]}, req_id), op)
        try:
            node = looked["Lookup"]["node"]
        except (KeyError, TypeError):
            die("lookup answered without a node")
        # A diverged path resolves to a Conflict versions list, not a
        # File node — the file is present (in one branch) either way.
        # The cross-visibility gate only asks presence, never which
        # branch wins; the diverged verdict names the branches.
        if "File" in node:
            print("present")
        elif isinstance(node.get("Conflict", {}).get("versions"), list) and node["Conflict"]["versions"]:
            print("present")
        else:
            die("lookup answered without a file node")
    elif op == "pending":
        ok = unwrap_ok(transact(sock, "observe", None, req_id), op)
        try:
            pending = ok["Observe"]["status"]["obligations"]["announcements"]
            print(int(len(pending)))
        except (KeyError, TypeError):
            die("observe answered without pending obligations")
    elif op == "delivered":
        ok = unwrap_ok(transact(sock, "observe", None, req_id), op)
        try:
            totals = ok["Observe"]["status"]["totals"]
            print(int(totals["announcements_delivered"]))
        except (KeyError, TypeError):
            die("observe answered without obligation totals")
    else:
        die("unknown op {!r} (want pause|resume|liveness|submit-mkdir|submit-file|lookup-file|pending|delivered)".format(op))


main(sys.argv)
