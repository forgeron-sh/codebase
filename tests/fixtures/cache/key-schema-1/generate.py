#!/usr/bin/env python3
"""The golden corpus of the task key, schema 1 (MIS-0054 K3, DEC-0060 3, design/06 C13).

An encoder written apart from the Rust one, from DEC-0060 and the encoding described in
docs/cache.md, writes for each set of components below `NN-name.json`: the components, the
expected preimage in hex and the expected key. The Rust test `crates/codebase-cache/tests/key.rs`
encodes the same components and compares byte for byte.

Run it only to ADD a set, or when `key_schema` is bumped (a new schema is a new directory and a
new decision): the files of schema 1 never change. `python3 generate.py` rewrites them here.
"""
import hashlib
import json
import os
import struct

SCHEMA = 1
DOMAIN = "codebase-task-key"


def u64(n):
    return struct.pack("<Q", n)


def fld(b):
    if isinstance(b, str):
        b = b.encode("utf-8")
    return u64(len(b)) + b


def lst(items, enc, sort=None):
    """A list: its count, then its items. `sort` is the sort key (raw field bytes, compared
    bytewise as Rust's `Ord` on strings does), or None to keep the order given."""
    items = list(items)
    if sort is not None:
        items = sorted(items, key=sort)
    return u64(len(items)) + b"".join(enc(i) for i in items)


def raw(x):
    return x.encode("utf-8") if isinstance(x, str) else x


def k_str(x):
    return raw(x)


def k_pair(p):
    return (raw(p[0]), raw(p[1]))


def k_named(n):
    return (raw(n["name"]), bytes.fromhex(n["digest"]))


def k_input(f):
    return (raw(f["path"]), 1 if f["executable"] else 0, bytes.fromhex(f["digest"]))


def k_link(l):
    return (raw(l["path"]), raw(l["target"]))


def k_env(e):
    return (raw(e["name"]), () if e["value"] is None else (bytes.fromhex(e["value"]),))


def opt(value, enc):
    if value is None:
        return b"\x00"
    return b"\x01" + enc(value)


def pair(p):
    return fld(p[0]) + fld(p[1])


def named(n):
    return fld(n["name"]) + fld(bytes.fromhex(n["digest"]))


def inputfile(f):
    return fld(f["path"]) + fld(b"\x01" if f["executable"] else b"\x00") + fld(bytes.fromhex(f["digest"]))


def link(l):
    return fld(l["path"]) + fld(l["target"])


def envhashed(e):
    return fld(e["name"]) + opt(e["value"], lambda v: fld(bytes.fromhex(v)))


def segment(s):
    # The words of a process keep their order; the NAME=value words too.
    return lst(s["env"], pair) + lst(s["argv"], fld)


def command(c):
    if c["kind"] == "run":
        return b"\x00" + lst(c["segments"], segment)
    return b"\x01" + fld(c["shell"]) + fld(c["text"])


def encode(c):
    out = fld(DOMAIN) + fld(struct.pack("<I", SCHEMA))
    out += fld(c["platform"])
    out += fld(c["project"]) + fld(c["task"])
    out += lst(c["matrix"], pair, k_pair)
    out += command(c["command"])
    out += fld(c["cwd"])
    out += fld(bytes.fromhex(c["toolchain"]))
    out += lst(c["env_hashed"], envhashed, k_env)
    out += lst(c["env_pass_names"], fld, k_str)
    out += lst(c["env_files"], named)  # the order the files are applied
    out += lst(c["inputs"], inputfile, k_input)
    out += lst(c["input_symlinks"], link, k_link)
    out += lst(c["dep_keys"], named, k_named)
    out += lst(c["dep_projects"], named, k_named)
    out += lst(c["manifests"], named, k_named)
    out += lst(c["lockfiles"], named, k_named)
    out += lst(c["global"], named, k_named)
    out += lst(c["outputs_decl"], fld, k_str)
    out += opt(c["options"]["network"], fld)
    out += lst(c["options"]["protected"], fld, k_str)
    return out


def h(text):
    return hashlib.sha256(text.encode()).hexdigest()


ZERO = "00" * 32


def base(**over):
    c = {
        "platform": "linux-x64-gnu",
        "project": "app",
        "task": "test",
        "matrix": [],
        "command": {"kind": "run", "segments": [{"env": [], "argv": ["cargo", "test"]}]},
        "cwd": "app",
        "toolchain": h("toolchain"),
        "env_hashed": [],
        "env_pass_names": [],
        "env_files": [],
        "inputs": [],
        "input_symlinks": [],
        "dep_keys": [],
        "dep_projects": [],
        "manifests": [],
        "lockfiles": [],
        "global": [],
        "outputs_decl": [],
        "options": {"network": None, "protected": []},
    }
    c.update(over)
    return c


def f(path, body, executable=False):
    return {"path": path, "executable": executable, "digest": h(body)}


def n(name, body):
    return {"name": name, "digest": h(body)}


SETS = [
    ("minimal", base()),
    ("empty-strings", base(platform="", project="", task="", cwd="", toolchain=ZERO)),
    ("a-bc-and-ab-c-first", base(command={"kind": "run", "segments": [{"env": [], "argv": ["a", "bc"]}]})),
    ("a-bc-and-ab-c-second", base(command={"kind": "run", "segments": [{"env": [], "argv": ["ab", "c"]}]})),
    ("script-sh", base(command={"kind": "script", "shell": "sh", "text": "cargo test && echo done\n"})),
    ("script-cmd", base(command={"kind": "script", "shell": "cmd", "text": "cargo test && echo done\r\n"})),
    ("chain-with-env-words", base(command={"kind": "run", "segments": [
        {"env": [["RUST_LOG", "debug"], ["A", ""]], "argv": ["cargo", "build"]},
        {"env": [], "argv": ["cargo", "test", "--", "--nocapture"]}]})),
    ("matrix-unsorted", base(task="build[os=linux,node=22]", matrix=[["os", "linux"], ["node", "22"], ["arch", "x64"]])),
    ("env-hashed-unset-and-empty", base(env_hashed=[
        {"name": "NODE_ENV", "value": h("production")},
        {"name": "EMPTY", "value": h("")},
        {"name": "UNSET", "value": None},
        {"name": "CODEBASE_MATRIX_OS", "value": h("linux")}])),
    ("env-hashed-reordered", base(env_hashed=[
        {"name": "UNSET", "value": None},
        {"name": "EMPTY", "value": h("")},
        {"name": "CODEBASE_MATRIX_OS", "value": h("linux")},
        {"name": "NODE_ENV", "value": h("production")}])),
    ("env-pass-names", base(env_pass_names=["TOKEN", "AWS_REGION", "HTTP_PROXY"])),
    ("env-files-in-order", base(env_files=[n("config/b.env", "B=1\n"), n("config/a.env", "A=1\n")])),
    ("env-files-other-order", base(env_files=[n("config/a.env", "A=1\n"), n("config/b.env", "B=1\n")])),
    ("inputs-unsorted", base(inputs=[
        f("app/src/main.rs", "fn main() {}\n"),
        f("app/Cargo.toml", "[package]\n"),
        f("app/build.sh", "#!/bin/sh\n", executable=True),
        f("app/src/lib.rs", "")])),
    ("inputs-exec-bit-differs", base(inputs=[f("app/build.sh", "#!/bin/sh\n", executable=False)])),
    ("input-symlinks", base(input_symlinks=[
        {"path": "app/link-b", "target": "../shared/b"},
        {"path": "app/link-a", "target": "src/a"}])),
    ("dep-keys", base(dep_keys=[n("lib#build", "k2"), n("app#codegen", "k1")])),
    ("dep-projects", base(dep_projects=[n("crates/core", "list-core"), n("crates/util", "list-util")])),
    ("manifests-and-lockfiles", base(
        manifests=[n("app/Cargo.toml", "[package]\n")],
        lockfiles=[n("Cargo.lock", "# lock\n"), n("tools/Cargo.lock", "# other\n")])),
    ("global", base(**{"global": [n("tools/node.toml", "node"), n("codebase.lock", "lock")]})),
    ("outputs-declared", base(outputs_decl=["dist/**", "/target/release/app", "!dist/tmp/**"])),
    ("options-network-none", base(options={"network": "none", "protected": ["secrets/**", ".git/**"]})),
    ("options-network-empty-string", base(options={"network": "", "protected": []})),
    ("unicode-and-controls", base(project="café", task="tést ", cwd="a\u0000b", command={"kind": "run", "segments": [{"env": [], "argv": ["é", "\n", "中文"]}]})),
    ("everything", base(
        platform="windows-arm64-msvc",
        project="crates/api", task="e2e[browser=chromium]", matrix=[["browser", "chromium"]],
        command={"kind": "script", "shell": "cmd", "text": "npm run e2e"},
        cwd="crates/api",
        env_hashed=[{"name": "CI", "value": h("1")}, {"name": "NOPE", "value": None}],
        env_pass_names=["SSH_AUTH_SOCK"],
        env_files=[n(".env.test", "K=V\n")],
        inputs=[f("crates/api/e2e/a.spec.ts", "test()"), f("crates/api/run.sh", "x", executable=True)],
        input_symlinks=[{"path": "crates/api/current", "target": "e2e"}],
        dep_keys=[n("crates/api#build", "k")],
        dep_projects=[n("crates/db", "l")],
        manifests=[n("crates/api/package.json", "{}")],
        lockfiles=[n("bun.lock", "lock")],
        outputs_decl=["playwright-report/**"],
        options={"network": "any", "protected": ["prod/**"]}, **{"global": [n("codebase.lock", "x")]})),
]


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    for index, (name, comps) in enumerate(SETS, start=1):
        pre = encode(comps)
        doc = {
            "components": comps,
            "preimage": pre.hex(),
            "key": hashlib.sha256(pre).hexdigest(),
        }
        path = os.path.join(here, "%02d-%s.json" % (index, name))
        with open(path, "w", newline="\n") as out:
            json.dump(doc, out, indent=2, sort_keys=False, ensure_ascii=True)
            out.write("\n")


if __name__ == "__main__":
    main()
