#!/usr/bin/env python3
"""Stage 2+3 stub owner: serves the Harness over a Unix socket with
the framing and shapes of `vectors.json` (one request per connection,
like the real server). The conflict version token is patched to a
distinct value so the Harness can isolate the conflicted
classification from ordinary lookup. The submit side enforces the v2
identity precondition exactly like the contract demands: a covered
kind without one refuses Malformed, a wrong token refuses
StaleEntry. Reads enforce the same bound when the caller names a
token: a replacement behind the path refuses StaleEntry instead of
serving foreign bytes, while absent stays path-only. Mutation calls
beyond the baseline vectors run against
a small in-memory namespace (`mut-*` paths plus the scripted
`stale-dir` fixture): creates, commits, renames, and deletes apply
there, so the Harness proves the adapter's write path end to end.
`stale-dir` is deliberately hidden from `readdir` — it exists only
to script one `StaleParent` for the recapture test. A test-only
race arm (`debug-replace-on-read`) performs the racing peer's
delete-plus-recreate inside the next read, so the Harness proves
the verify-then-read window refuses. Temporary,
local-only, never part of the appex."""

import hashlib
import json
import socket
import struct
import sys

SOCK_PATH = sys.argv[1]
VECTORS_PATH = sys.argv[2]
CONFLICT_TOKEN = "99" * 32


def load(name):
    with open(VECTORS_PATH) as handle:
        vectors = json.load(handle)
    for vector in vectors:
        if vector["name"] == name:
            return vector["json"]
    raise KeyError(name)


READDIR_OK = load("readdir/ok")
for entry in READDIR_OK["result"]["ok"]["Readdir"]["entries"]:
    node = entry["node"]
    if "Conflict" in node:
        for version in node["Conflict"]["versions"]:
            inner = version["node"]
            if "File" in inner:
                inner["File"]["identity"] = CONFLICT_TOKEN

# The shared wire vector predates closure-wide identity uniqueness:
# its `agreed` merged dir repeats `hello.txt`'s token. Enumeration now
# fails closed on a repeated token, so this stub retargets that one
# row. The vector stays byte-for-byte for the wire-format tests.
MERGED_DIR_TOKEN = "cd12ab34" * 8
for entry in READDIR_OK["result"]["ok"]["Readdir"]["entries"]:
    if entry["name"] == "agreed" and "MergedDir" in entry["node"]:
        entry["node"]["MergedDir"]["identity"] = MERGED_DIR_TOKEN


def result_ok(op_body):
    return {"ok": op_body}


def result_err(code, message):
    return {"err": {"code": code, "message": message}}


# Entry tokens the stub serves, mirroring the readdir sample.
TOKENS = {}
for _entry in READDIR_OK["result"]["ok"]["Readdir"]["entries"]:
    _node = _entry["node"]
    _kind = next(iter(_node))
    if _kind != "Conflict" and _node[_kind].get("identity") is not None:
        TOKENS[_entry["name"]] = _node[_kind]["identity"]

# A nested conflict under `notes/`, exercising the replay path the
# root fixture cannot: the report name must disambiguate against a
# real sibling (`deep.txt.wyrd-conflict.txt` is a served file, so
# the report becomes `deep.txt.wyrd-conflict-2.txt`) and lookup and
# hydration must replay that assignment through the parent
# listing. Tokens match the root conflict marker so the
# conflicted/absent classifications keep one meaning.
NESTED_CONFLICT_VERSIONS = [
    {
        "snapshot": "33",
        "timestamp": 1720000120000,
        "node": {
            "File": {
                "size": 3,
                "executable": False,
                "chunks": ["33"],
                "identity": CONFLICT_TOKEN,
            }
        },
    },
    {
        "snapshot": "44",
        "timestamp": 1720000180000,
        "node": {
            "File": {
                "size": 4,
                "executable": False,
                "chunks": ["44"],
                "identity": CONFLICT_TOKEN,
            }
        },
    },
]
NESTED_REAL_TOKEN = "dc" * 32
TOKENS["notes/deep.txt.wyrd-conflict.txt"] = NESTED_REAL_TOKEN
NESTED_REAL_NODE = {
    "File": {
        "size": 7,
        "executable": False,
        "chunks": ["dd"],
        "identity": NESTED_REAL_TOKEN,
    }
}

# The mutation namespace: path -> {kind, identity, size, content}.
# Baseline vector paths stay static; everything the Harness creates
# lives here under `mut-*` names (plus the scripted fixtures
# below), so the Stage 2 assertions never see adapter writes.
STATE = {}
MINT = [0]
STALE_DIR = "stale-dir"
STALE_DIR_TOKEN = "ed" * 32

# A torn-create fixture: the first CreateFile under `stale-retry`
# drops its reply and replaces the namespace, so a caller that reuses
# the captured parent token gets StaleParent on its retry. A caller
# that captures a fresh token per attempt converges.
STALE_RETRY_DIR = "stale-retry"
STALE_RETRY_ARMED = {"value": True}
CAPTURE_STALE_ONCE = {"value": False}
NAMESPACE_INSTANCE = {"value": 9}


def mint_token():
    MINT[0] += 1
    return ("%02x" % (MINT[0] % 256)) * 32


# `stale-dir` scripts one StaleParent: the first CreateFile under
# it refuses, the recaptured retry commits. A per-process flag, so
# the Harness proves exactly one recapture.
STALE_ONCE = {STALE_DIR: True}


# A test-only race arm: the next `read` of an armed path performs
# a delete-plus-recreate (new token, new content) before
# evaluating, simulating the peer that replaces the entry between
# the caller's verify lookup and its read. Armed by
# `debug-replace-on-read`, consumed by the next read of that path.
REPLACE_ON_READ = {}

# A test-only race arm for the post-create lookup: the next `lookup`
# of an armed path replaces the entry (with the requested kind)
# before answering, simulating a peer that deletes and recreates the
# name in the round trip after a terminal create answer.
REPLACE_ON_LOOKUP = {}


def token_for(path):
    if path in STATE:
        return STATE[path]["identity"]
    return TOKENS.get(path)


def rotate_entry(path, kind="file"):
    # The racing peer's delete-plus-recreate, in one step: the path
    # keeps its name but the entry (token and content) is new. A
    # `dir` replacement drives the mkdir wrong-kind case.
    if path not in STATE:
        return
    if kind == "dir":
        STATE[path] = {
            "kind": "dir", "identity": mint_token(), "size": 0, "content": "",
            "executable": False,
        }
        return
    replacement = bytes("replacement", "utf-8").hex()
    STATE[path] = {
        "kind": "file",
        "identity": mint_token(),
        "size": len(bytes.fromhex(replacement)),
        "content": replacement,
        "executable": False,
    }


# The served content base is derived from the content itself
# (truncated SHA-256 over the bytes), exactly like a real owner's
# content addressing: a same-size edit produces a different chunk
# list, so size alone never identifies content. Empty content keeps
# the legacy `aa` marker the vectors pin.
def derive_chunks(content_hex):
    if not content_hex:
        return ["aa"]
    return [hashlib.sha256(bytes.fromhex(content_hex)).hexdigest()[:32]]


def state_node(path, entry):
    if entry["kind"] == "dir":
        return {"Dir": {"subtree": "", "identity": entry["identity"]}}
    return {
        "File": {
            "size": entry["size"],
            "executable": entry.get("executable", False),
            "chunks": derive_chunks(entry["content"]),
            "identity": entry["identity"],
        }
    }


def parent_of(path):
    return path.rsplit("/", 1)[0] if "/" in path else ""


def parent_exists(parent):
    if parent == "":
        return True
    if parent == STALE_DIR:
        return True
    if parent in STATE and STATE[parent]["kind"] == "dir":
        return True
    return parent in ("notes", "agreed", "disagreed")


def answer(op, params):
    if op == "debug-seed-legacy":
        # Test-only: seed an identity-less file the Harness resolves
        # through its legacy reference before minting it below.
        seed_path = (params or {}).get("path", "")
        content_hex = (params or {}).get("content_hex", "")
        if not seed_path or seed_path in STATE or seed_path in BASELINE_NAMES:
            return result_err("AlreadyExists", "a seeded path is new, never a collision")
        if not parent_exists(parent_of(seed_path)):
            return result_err("NotFound", "no such parent")
        try:
            seed_size = len(bytes.fromhex(content_hex)) if content_hex else 0
        except ValueError:
            return result_err("Malformed", "seed content is hex")
        STATE[seed_path] = {"kind": "file", "identity": None, "size": seed_size, "content": content_hex, "executable": False}
        return result_ok({"DebugSeeded": {"path": seed_path}})
    if op == "debug-mint":
        # Test-only: mint an identity onto a seeded path, retiring
        # its legacy reference the same rule a real mint enforces.
        # A second mint refuses: no real owner re-mints an
        # identified path.
        mint_path = (params or {}).get("path", "")
        if mint_path not in STATE:
            return result_err("NotFound", "no such path")
        if STATE[mint_path]["identity"] is not None:
            return result_err("AlreadyExists", "the path already carries an identity")
        STATE[mint_path]["identity"] = mint_token()
        return result_ok({"DebugMinted": {"path": mint_path}})
    if op == "debug-copy-identity":
        # Test-only: give one path another path's token, modelling a
        # copied EntryIdentity. Two paths sharing one token must never
        # collapse into one File Provider item identifier.
        dst = (params or {}).get("path", "")
        src = (params or {}).get("from", "")
        if dst not in STATE or src not in STATE:
            return result_err("NotFound", "both paths must exist")
        STATE[dst]["identity"] = STATE[src]["identity"]
        return result_ok({"DebugCopied": {"path": dst}})
    if op == "debug-set-executable":
        # Test-only: set the executable bit on a stub file, modelling
        # a peer that authored an executable entry. The next content
        # edit through the adapter must preserve it.
        exec_path = (params or {}).get("path", "")
        if exec_path not in STATE:
            return result_err("NotFound", "no such path")
        if STATE[exec_path]["kind"] != "file":
            return result_err("NotAFile", "not a file")
        STATE[exec_path]["executable"] = bool((params or {}).get("executable", True))
        return result_ok({"DebugExecutable": {"path": exec_path}})
    if op == "debug-replace-on-read":
        # Test-only: arm the verify-then-read race for one path. The
        # next `read` of the armed path performs the racing peer's
        # delete-plus-recreate before evaluating, so the Harness
        # proves a replacement between verify and read refuses.
        arm_path = (params or {}).get("path", "")
        if arm_path not in STATE:
            return result_err("NotFound", "no such path")
        if STATE[arm_path]["kind"] != "file":
            return result_err("NotAFile", "not a file")
        REPLACE_ON_READ[arm_path] = True
        return result_ok({"DebugArmed": {"path": arm_path}})
    if op == "debug-replace-on-lookup":
        # Armed before the create: the path exists by the time the
        # post-create lookup consumes the race.
        arm_path = (params or {}).get("path", "")
        if not arm_path:
            return result_err("NotFound", "no path armed")
        REPLACE_ON_LOOKUP[arm_path] = (params or {}).get("kind", "file")
        return result_ok({"DebugArmed": {"path": arm_path}})
    path = (params or {}).get("path", "")
    if op == "lookup":
        if path in REPLACE_ON_LOOKUP:
            rotate_entry(path, REPLACE_ON_LOOKUP.pop(path))
        if path in STATE:
            entry = STATE[path]
            return result_ok(
                {"Lookup": {"node": state_node(path, entry), "generation": 3, "revision": 9}}
            )
        if path == STALE_DIR:
            return result_ok(
                {
                    "Lookup": {
                        "node": {"Dir": {"subtree": "", "identity": STALE_DIR_TOKEN}},
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        if path == "hello.txt":
            node = dict(READDIR_OK["result"]["ok"]["Readdir"]["entries"][0]["node"])
            return result_ok({"Lookup": {"node": node, "generation": 3, "revision": 9}})
        if path == "legacy.bin":
            for entry in READDIR_OK["result"]["ok"]["Readdir"]["entries"]:
                if entry["name"] == "legacy.bin":
                    return result_ok(
                        {"Lookup": {"node": entry["node"], "generation": 3, "revision": 9}}
                    )
            return result_err("NotFound", "no such path")
        if path == "notes":
            node = dict(READDIR_OK["result"]["ok"]["Readdir"]["entries"][1]["node"])
            return result_ok({"Lookup": {"node": node, "generation": 3, "revision": 9}})
        if path == "notes/deep.txt":
            return result_ok(
                {
                    "Lookup": {
                        "node": {"Conflict": {"versions": NESTED_CONFLICT_VERSIONS}},
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        if path == "notes/deep.txt.wyrd-conflict.txt":
            return result_ok(
                {"Lookup": {"node": NESTED_REAL_NODE, "generation": 3, "revision": 9}}
            )
        if path == "split.txt":
            for entry in READDIR_OK["result"]["ok"]["Readdir"]["entries"]:
                if entry["name"] == "split.txt":
                    return result_ok(
                        {"Lookup": {"node": entry["node"], "generation": 3, "revision": 9}}
                    )
        return result_err("NotFound", "no such path")
    if op == "stat":
        if path in STATE:
            entry = STATE[path]
            return result_ok(
                {
                    "Stat": {
                        "attr": {
                            "kind": "Dir" if entry["kind"] == "dir" else "File",
                            "size": entry["size"],
                            "executable": entry.get("executable", False),
                            "identity": entry["identity"],
                        },
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        if path == STALE_DIR:
            return result_ok(
                {
                    "Stat": {
                        "attr": {
                            "kind": "Dir",
                            "size": 0,
                            "executable": False,
                            "identity": STALE_DIR_TOKEN,
                        },
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        if path == "hello.txt":
            return result_ok(
                {
                    "Stat": {
                        "attr": {
                            "kind": "File",
                            "size": 26,
                            "executable": False,
                            "identity": "ab12" * 16,
                        },
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        if path == "":
            return result_ok(
                {
                    "Stat": {
                        "attr": {"kind": "Dir", "size": 0, "executable": False},
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        return result_err("NotFound", "no such path")
    if op == "readdir":
        if path == "":
            entries = list(READDIR_OK["result"]["ok"]["Readdir"]["entries"])
            for name in sorted(STATE):
                if "/" not in name:
                    entries.append({"name": name, "node": state_node(name, STATE[name])})
            return result_ok({"Readdir": {"entries": entries, "generation": 3, "revision": 9}})
        if path in STATE and STATE[path]["kind"] == "dir":
            entries = [
                {"name": name.rsplit("/", 1)[1], "node": state_node(name, STATE[name])}
                for name in sorted(STATE)
                if parent_of(name) == path
            ]
            return result_ok({"Readdir": {"entries": entries, "generation": 3, "revision": 9}})
        if path in ("agreed", "disagreed"):
            return result_ok({"Readdir": {"entries": [], "generation": 3, "revision": 9}})
        if path == "notes":
            return result_ok(
                {
                    "Readdir": {
                        "entries": [
                            {
                                "name": "deep.txt",
                                "node": {"Conflict": {"versions": NESTED_CONFLICT_VERSIONS}},
                            },
                            {
                                "name": "deep.txt.wyrd-conflict.txt",
                                "node": NESTED_REAL_NODE,
                            },
                        ],
                        "generation": 3,
                        "revision": 9,
                    }
                }
            )
        return result_err("NotFound", "no such directory")
    if op == "read":
        wanted = (params or {}).get("identity")
        if path in REPLACE_ON_READ:
            del REPLACE_ON_READ[path]
            rotate_entry(path)
        if wanted is not None and token_for(path) != wanted:
            return result_err(
                "StaleEntry", "stale entry identity for %r" % path
            )
        if path in STATE:
            entry = STATE[path]
            if entry["kind"] != "file":
                return result_err("NotAFile", "not a file")
            return result_ok(
                {"Read": {"bytes_hex": entry["content"], "generation": 3, "revision": 9}}
            )
        if path == "hello.txt":
            return result_ok(
                {"Read": {"bytes_hex": "68656c6c6f", "generation": 3, "revision": 9}}
            )
        return result_err("NotFound", "no such path")
    if op == "capture-parent":
        if CAPTURE_STALE_ONCE["value"]:
            # The head set changed but no projection is published yet:
            # the owner has no token to give this capture.
            CAPTURE_STALE_ONCE["value"] = False
            return result_err("StaleParent", "no parent projection yet")
        return result_ok({"ParentToken": {"token": {
            "instance": NAMESPACE_INSTANCE["value"], "counter": 3}}})
    if op == "submit":
        return answer_submit(params or {})
    return result_err("UnsupportedOperation", "unknown op %s" % op)


COVERED = ("CommitFile", "AppendFile", "Unlink", "Rmdir", "Rename", "SetAttrs")


def committed(size, executable=False):
    return result_ok(
        {
            "Submitted": {
                "outcome": {
                    "Committed": {
                        "size": size,
                        "executable": executable,
                        "chunks": ["aa"],
                    }
                }
            }
        }
    )


class DropConnection(Exception):
    """The stub drops the connection instead of answering: the
    client's unconfirmed path, never a frame."""


# One-shot drops keyed by (kind, path): the first submit with a
# `drop-before/*` path closes before processing (nothing landed —
# reconcile must find absence and retry); the first with a
# `drop-after/*` path processes, then closes without answering
# (the write landed — reconcile must report unknown, never claim
# success or failure). Later submits run normally.
DROP = {}


def claim_drop(name, path):
    if "/" not in path:
        return None
    if path.split("/")[0] not in ("drop-before", "drop-after"):
        return None
    key = (name, path)
    if key in DROP:
        return None
    DROP[key] = True
    return path.split("/")[0]


BASELINE_NAMES = {"hello.txt", "notes", "legacy.bin", "agreed", "disagreed", "split.txt"}


def answer_mkdir(body):
    path = body.get("path", "")
    if path in STATE or path in BASELINE_NAMES:
        return result_err("AlreadyExists", "an entry already names %r" % path)
    if not parent_exists(parent_of(path)):
        return result_err("NotFound", "no such parent")
    STATE[path] = {"kind": "dir", "identity": mint_token(), "size": 0, "content": "", "executable": False}
    return result_ok({"Submitted": {"outcome": "Done"}})


def answer_create(body):
    path = body.get("path", "")
    parent = body.get("parent", {})
    if (not isinstance(parent, dict)
            or parent.get("instance") != NAMESPACE_INSTANCE["value"]):
        return result_err("StaleParent", "previous owner instance")
    if parent_of(path) == STALE_DIR and STALE_ONCE.get(STALE_DIR):
        STALE_ONCE[STALE_DIR] = False
        return result_err("StaleParent", "the directory changed before create")
    if path in STATE or path in BASELINE_NAMES:
        return result_err("AlreadyExists", "an entry already names %r" % path)
    if not parent_exists(parent_of(path)):
        return result_err("NotFound", "no such parent")
    STATE[path] = {"kind": "file", "identity": mint_token(), "size": 0, "content": "", "executable": False}
    return result_ok(
        {"Submitted": {"outcome": {"Created": {"size": 0, "executable": False, "chunks": []}}}}
    )


def answer_stateful(name, body, path, entry):
    if name == "CommitFile":
        if entry["kind"] != "file":
            return result_err("IsDirectory", "not a file")
        # The full content base is checked, not just the size: a
        # same-size edit with different chunks is still stale, and the
        # executable bit belongs to the base like size and chunks. The
        # expected chunks are derived from the currently served
        # content, like a real owner's content addressing.
        base = body.get("base", {})
        if (
            not isinstance(base, dict)
            or base.get("size") != entry["size"]
            or bool(base.get("executable", False)) != bool(entry.get("executable", False))
            or base.get("chunks") != derive_chunks(entry["content"])
        ):
            return result_err("Stale", "the content changed before commit")
        content = body.get("content_hex", "")
        entry["content"] = content
        entry["size"] = len(bytes.fromhex(content))
        entry["executable"] = bool(body.get("executable", False))
        return committed(entry["size"], entry["executable"])
    if name == "AppendFile":
        if entry["kind"] != "file":
            return result_err("IsDirectory", "not a file")
        entry["content"] += body.get("content_hex", "")
        entry["size"] = len(bytes.fromhex(entry["content"]))
        return result_ok({"Submitted": {"outcome": "Done"}})
    if name == "Unlink":
        if entry["kind"] != "file":
            return result_err("IsDirectory", "is a directory")
        del STATE[path]
        return result_ok({"Submitted": {"outcome": "Done"}})
    if name == "Rmdir":
        if entry["kind"] != "dir":
            return result_err("NotADirectory", "not a directory")
        if any(parent_of(other) == path for other in STATE):
            return result_err("DirectoryNotEmpty", "the directory is not empty")
        del STATE[path]
        return result_ok({"Submitted": {"outcome": "Done"}})
    if name == "Rename":
        dest = body.get("to", "")
        if dest in STATE or dest in BASELINE_NAMES:
            return result_err("AlreadyExists", "an entry already names %r" % dest)
        if not parent_exists(parent_of(dest)):
            return result_err("NotFound", "no such parent")
        STATE[dest] = entry
        del STATE[path]
        return result_ok({"Submitted": {"outcome": "Done"}})
    return result_ok({"Submitted": {"outcome": "Done"}})


def answer_submit(params):
    kind = (params or {}).get("kind", {})
    if len(kind) != 1:
        return result_err("Malformed", "the submit names exactly one kind")
    name, body = next(iter(kind.items()))
    if name == "Fold":
        return result_err("UnsupportedOperation", "the stub answers no folds")
    path = body.get("from", body.get("path", ""))
    if (name == "CreateFile" and path.split("/")[0] == STALE_RETRY_DIR
            and STALE_RETRY_ARMED["value"]):
        # A peer pass replaces the namespace after the first, torn
        # attempt. Nothing landed; the retry needs a fresh token.
        STALE_RETRY_ARMED["value"] = False
        NAMESPACE_INSTANCE["value"] += 1
        CAPTURE_STALE_ONCE["value"] = True
        raise DropConnection()
    drop = claim_drop(name, path)
    if drop == "drop-before":
        raise DropConnection()
    if name == "Mkdir":
        result = answer_mkdir(body)
    elif name == "CreateFile":
        result = answer_create(body)
    elif name not in COVERED:
        result = result_err("UnsupportedOperation", "unknown submit kind %s" % name)
    else:
        result = answer_covered(name, body, path)
    if drop == "drop-after":
        raise DropConnection()
    return result


def answer_covered(name, body, path):
    # Entry-addressed kinds require the v2 precondition, exactly like
    # the owner: absent is Malformed, never a silent path-only write.
    # The token is compared on every path — the baseline fixtures
    # and the stateful namespace alike.
    expected = body.get("expected_identity")
    if not isinstance(expected, str) or len(expected) != 64:
        return result_err("Malformed", "a covered kind carries expected_identity")
    if path == "split.txt" or path == "notes/deep.txt":
        # The conflict fixtures: a live conflicted path refuses every
        # covered kind as Conflicted, exactly like the owner — the
        # inspector must surface it, never write through it.
        return result_err("Conflicted", "path is conflicted across heads")
    if path in STATE:
        entry = STATE[path]
        if expected != entry["identity"]:
            return result_err(
                "StaleEntry",
                "stale entry identity for %r: expected %s, found %s"
                % (path, expected, entry["identity"]),
            )
        return answer_stateful(name, body, path, entry)
    if path not in TOKENS:
        return result_err("NotFound", "no such path")
    if expected != TOKENS[path]:
        return result_err(
            "StaleEntry",
            "stale entry identity for %r: expected %s, found %s" % (path, expected, TOKENS[path]),
        )
    if name == "CommitFile":
        size = len(bytes.fromhex(body.get("content_hex", "")))
        return committed(size)
    return result_ok({"Submitted": {"outcome": "Done"}})


def read_exact(conn, count):
    data = b""
    while len(data) < count:
        chunk = conn.recv(count - len(data))
        if not chunk:
            raise ConnectionError("peer closed mid-frame")
        data += chunk
    return data


def main():
    try:
        import os

        os.unlink(SOCK_PATH)
    except OSError:
        pass
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(SOCK_PATH)
    listener.listen(16)
    print("stub listening %s" % SOCK_PATH, flush=True)
    while True:
        conn, _ = listener.accept()
        try:
            prefix = read_exact(conn, 4)
            (length,) = struct.unpack(">I", prefix)
            body = read_exact(conn, length)
            request = json.loads(body.decode("utf-8"))
            if request.get("v") != 2:
                response = {
                    "v": 2,
                    "id": request.get("id", 0),
                    "result": {
                        "err": {
                            "code": "UnknownVersion",
                            "message": "unsupported wire version %s, want 2" % (request.get("v"),),
                        }
                    },
                }
            else:
                response = {
                    "v": 2,
                    "id": request["id"],
                    "result": answer(request["op"], request.get("params")),
                }
            payload = json.dumps(response).encode("utf-8")
            conn.sendall(struct.pack(">I", len(payload)) + payload)
        except DropConnection:
            pass
        except ConnectionError:
            pass
        finally:
            conn.close()


main()
