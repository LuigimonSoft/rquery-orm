"""VAL-001-08a: 29 isolated compile-fail oracles (22 macro messages, 7 Rust codes); no DB access."""
import argparse
import hashlib
import json
import os
from pathlib import Path as P
import stat
import signal
import subprocess
import sys
import tempfile
import time
import tomllib

root = P(__file__).resolve().parents[1]
e = None
deadline = None
settled = False
package_version = None
source_pins = {}

def need(ok, why):
    if not ok:
        raise ValueError(why)

def rec(name, obj):
    with (e / name).open("x", encoding="utf-8") as f:
        json.dump(obj, f, indent=2, sort_keys=True)
        f.write("\n")

def digest(p):
    with p.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()

def pin(p):
    s = p.lstat()
    need(stat.S_ISREG(s.st_mode) and p.resolve() == p, "not regular canonical: " + str(p))
    return dict(bytes=s.st_size, sha256=digest(p), mode=stat.S_IMODE(s.st_mode),
                dev=s.st_dev, ino=s.st_ino)

def pairs(items):
    result = {}
    for key, value in items:
        need(key not in result, "duplicate JSON key")
        result[key] = value
    return result

def strict(b):
    return json.loads(b, object_pairs_hook=pairs,
                      parse_constant=lambda x: (_ for _ in ()).throw(ValueError(x)))

fixture_pins = {
    "tests/val_001_08a_ui/d01a_bare_custom.rs": [
        228,
        "9f59398e2cd5103baa7db64c6b80928c8247a3435e86d0f6cfdb99505bf38300"
    ],
    "tests/val_001_08a_ui/d01b_non_string_custom.rs": [
        235,
        "376523d8bf6b5c323a97bce54928d37a70bc5192b0b26710532f75d0a33f129f"
    ],
    "tests/val_001_08a_ui/d01c_suffixed_custom.rs": [
        246,
        "88a52f7f30a493cd335bb1dfa4bd275bab7590fd764307712708405add13a7e2"
    ],
    "tests/val_001_08a_ui/d02a_call_path.rs": [
        242,
        "bbd95f38ec56d02c5fb4e9a9cfe17288334e13e045d1552639e2426bae41f4d4"
    ],
    "tests/val_001_08a_ui/d02b_closure_path.rs": [
        241,
        "021d909b26e48f7b4d01594eb7a22809a8bc3c55ba2aa7a2e239b17d1e81a743"
    ],
    "tests/val_001_08a_ui/d02c_turbofish_path.rs": [
        247,
        "b14bb0218271af51c606ad1982108eb7bf5a994d73246753ee39a0c0f006575e"
    ],
    "tests/val_001_08a_ui/d02d_qualified_trait_path.rs": [
        254,
        "4884653ed6b0b74487cdca8338120b4ba7f2b4b7b7db3f6ad3cdc7326f9ba198"
    ],
    "tests/val_001_08a_ui/d02e_raw_path.rs": [
        242,
        "75c49423152597e47041c075466a81e651034844018b0b8c07c3911ac8fb250b"
    ],
    "tests/val_001_08a_ui/d02f_whitespace_path.rs": [
        242,
        "32c3a615d48ebab31d39e5c0dc067718aa1c559705dbdba26683ed8a388e9d49"
    ],
    "tests/val_001_08a_ui/d02g_empty_path.rs": [
        233,
        "49064c5b8bbde998d11b5bb662ef58da1c4d2cc86e44023fea992f7ab1919ee1"
    ],
    "tests/val_001_08a_ui/d03a_duplicate_custom.rs": [
        260,
        "1625bb580774a6da00dd0077a263ad3652cd18ce072d350c59bd0c927fca71b7"
    ],
    "tests/val_001_08a_ui/d03b_duplicate_across_attrs.rs": [
        274,
        "9c5e6a3cca793e2ed21546f2263db515296de20e4dab2c464fac06de67c3f208"
    ],
    "tests/val_001_08a_ui/d04a_orphan_message.rs": [
        247,
        "415e3a973d7fb093056d84506d7330407000bceff0b2f02aad36a7cf8b396aa5"
    ],
    "tests/val_001_08a_ui/d04b_duplicate_message.rs": [
        280,
        "37749e3fb617165191e2d8d7275b7aed2e3526e9483a390a595d0a98475ad2fa"
    ],
    "tests/val_001_08a_ui/d05a_non_string_message.rs": [
        261,
        "5a2b8f0182608fc44efa26d4e69d44f3d05700f052782f1af64dab0926f0916c"
    ],
    "tests/val_001_08a_ui/d05b_suffixed_message.rs": [
        273,
        "4b311bf8d526ed5c7c150841932c85ff61ce502a5bc02a21b095a0905c19127e"
    ],
    "tests/val_001_08a_ui/d06a_relation.rs": [
        293,
        "1c916325438d6bbb02b19b6c947e06cf362be0e6268a0f7848c53713e245973d"
    ],
    "tests/val_001_08a_ui/d06b_unsupported_type.rs": [
        255,
        "3c694d1a6e89cfd5150f85e01e59be04ba652d20473097d85523ac4e07ce45e1"
    ],
    "tests/val_001_08a_ui/d06c_qualified_type.rs": [
        253,
        "23bd3ada848cadc033a8b0f463eaee8553b4ea5afaa3188442537cbed2fc2bdd"
    ],
    "tests/val_001_08a_ui/d06d_alias_type.rs": [
        258,
        "6c066899e6dff7ce8869680b2bf819e4795b3014b955d5598b1bb0674c927543"
    ],
    "tests/val_001_08a_ui/d07a_missing_function.rs": [
        212,
        "091e83189adecdd1cddbdbed0d108f71e761924ec4218a26c8a995bc864c6b36"
    ],
    "tests/val_001_08a_ui/d08a_wrong_string_arg.rs": [
        243,
        "c7d4b9e3860c1b54ea3943999c9975d5bbbbf7218310a3a77554c813c8b5adc9"
    ],
    "tests/val_001_08a_ui/d08b_wrong_numeric_arg.rs": [
        236,
        "c3c3d890f54b3a3e66e09c06fe87bc372f8f98234975931f7839f01dbe976686"
    ],
    "tests/val_001_08a_ui/d08c_optional_wrapper_arg.rs": [
        259,
        "bd54ea984561f2e54584724a556295aee01cb1818dc7583558dfcd20b279da44"
    ],
    "tests/val_001_08a_ui/d09a_wrong_return.rs": [
        256,
        "fb211d0849ed0b91e5f2cb9505ada032163f51d80a121298c38dba25845cbc9f"
    ],
    "tests/val_001_08a_ui/d09b_async_function.rs": [
        246,
        "d3569e66fcdec3600639ad9bc083084420e7ee751551d85eb93b0bbaba8c20d0"
    ],
    "tests/val_001_08a_ui/d10a_unsafe_function.rs": [
        247,
        "43954b9eb13c2e24fe1bf59c3e22aa02dcab1e41828565e0595c1c47e59749cb"
    ],
    "tests/val_001_08a_ui/d01d_ambiguous_assignment.rs": [
        238,
        "b7577619dedd1b50ebf5d97e7aecd8b297b3948e43ac0e56da7f605ae8036c02"
    ],
    "tests/val_001_08a_ui/d05c_ambiguous_message_assignment.rs": [
        268,
        "9def52d9d360bd7d4715fe2a7c7e62636e528b08fc9a3dbd199aaee0b205c73b"
    ]
}
fixture_pins = {path: tuple(value) for path, value in fixture_pins.items()}

diagnostics = {
    "d01a_bare_custom": [
        {
            "message": "custom requires a string literal",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d01b_non_string_custom": [
        {
            "message": "custom requires a string literal",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d01c_suffixed_custom": [
        {
            "message": "custom requires a string literal",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02a_call_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02b_closure_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02c_turbofish_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02d_qualified_trait_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02e_raw_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02f_whitespace_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d02g_empty_path": [
        {
            "message": "custom requires a named function path",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d03a_duplicate_custom": [
        {
            "message": "duplicate custom",
            "line": 8,
            "column_start": 34,
            "column_end": 40,
            "byte_start": 205,
            "byte_end": 211,
            "primary_text": "custom"
        }
    ],
    "d03b_duplicate_across_attrs": [
        {
            "message": "duplicate custom",
            "line": 9,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 219,
            "byte_end": 225,
            "primary_text": "custom"
        }
    ],
    "d04a_orphan_message": [
        {
            "message": "error_custom requires custom",
            "line": 8,
            "column_start": 14,
            "column_end": 26,
            "byte_start": 185,
            "byte_end": 197,
            "primary_text": "error_custom"
        }
    ],
    "d04b_duplicate_message": [
        {
            "message": "duplicate error_custom",
            "line": 8,
            "column_start": 54,
            "column_end": 66,
            "byte_start": 225,
            "byte_end": 237,
            "primary_text": "error_custom"
        }
    ],
    "d05a_non_string_message": [
        {
            "message": "error_custom requires a string literal",
            "line": 8,
            "column_start": 34,
            "column_end": 46,
            "byte_start": 205,
            "byte_end": 217,
            "primary_text": "error_custom"
        }
    ],
    "d05b_suffixed_message": [
        {
            "message": "error_custom requires a string literal",
            "line": 8,
            "column_start": 34,
            "column_end": 46,
            "byte_start": 205,
            "byte_end": 217,
            "primary_text": "error_custom"
        }
    ],
    "d06a_relation": [
        {
            "message": "custom is not supported on relation fields",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d06b_unsupported_type": [
        {
            "message": "custom requires String, i32, i64, bool or their direct Option forms",
            "line": 9,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 202,
            "byte_end": 208,
            "primary_text": "custom"
        }
    ],
    "d06c_qualified_type": [
        {
            "message": "custom requires String, i32, i64, bool or their direct Option forms",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d06d_alias_type": [
        {
            "message": "custom requires String, i32, i64, bool or their direct Option forms",
            "line": 9,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 205,
            "byte_end": 211,
            "primary_text": "custom"
        }
    ],
    "d07a_missing_function": [
        {
            "code": "E0425"
        }
    ],
    "d08a_wrong_string_arg": [
        {
            "code": "E0308"
        }
    ],
    "d08b_wrong_numeric_arg": [
        {
            "code": "E0308"
        }
    ],
    "d08c_optional_wrapper_arg": [
        {
            "code": "E0308"
        }
    ],
    "d09a_wrong_return": [
        {
            "code": "E0308"
        }
    ],
    "d09b_async_function": [
        {
            "code": "E0308"
        }
    ],
    "d10a_unsafe_function": [
        {
            "code": "E0308"
        }
    ],
    "d01d_ambiguous_assignment": [
        {
            "message": "custom requires a string literal",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 185,
            "byte_end": 191,
            "primary_text": "custom"
        }
    ],
    "d05c_ambiguous_message_assignment": [
        {
            "message": "error_custom requires a string literal",
            "line": 8,
            "column_start": 34,
            "column_end": 46,
            "byte_start": 205,
            "byte_end": 217,
            "primary_text": "error_custom"
        }
    ]
}

def check_sources():
    for path, identity in source_pins.items():
        need(pin(root / path) == identity, "source changed: " + path)
    for path, expected in fixture_pins.items():
        v = pin(root / path)
        need((v["bytes"], v["sha256"]) == expected, "fixture changed: " + path)

def invoke(label, argv):
    global settled
    settled = False
    timeout = min(120, deadline - time.monotonic())
    need(timeout > 0, "diagnostic budget exhausted")
    rec(label + "-argv.json", dict(argv=argv, cwd=str(root), timeout=timeout))
    rc = None
    cause = None
    start = time.monotonic()
    try:
        with (e / (label + ".stdout")).open("xb") as out, (e / (label + ".stderr")).open("xb") as err:
            p = subprocess.Popen(argv, cwd=root, stdin=subprocess.DEVNULL, stdout=out,
                                 stderr=err, start_new_session=True)
            try:
                end = time.monotonic() + timeout
                while p.poll() is None:
                    need(time.monotonic() < end, "fixture timeout")
                    need(os.fstat(out.fileno()).st_size + os.fstat(err.fileno()).st_size <= 8 * 1024 * 1024,
                         "fixture output over cap")
                    time.sleep(.05)
                rc = p.returncode
            finally:
                if p.poll() is None:
                    try:
                        os.killpg(p.pid, signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                    rc = p.wait(timeout=5)
            need(os.fstat(out.fileno()).st_size + os.fstat(err.fileno()).st_size <= 8 * 1024 * 1024,
                 "fixture output over cap")
            try:
                os.killpg(p.pid, 0)
            except ProcessLookupError:
                settled = True
            need(settled, "process group still observed after wait")
            need(time.monotonic() < deadline, "diagnostic deadline elapsed")
    except BaseException as ex:
        cause = type(ex).__name__ + ": " + str(ex)
        raise
    finally:
        rec(label + "-exit.json", dict(raw_exit=rc, cause=cause, settled=settled,
                                     seconds=time.monotonic()-start))
    return rc, (e / (label + ".stdout")).read_bytes(), (e / (label + ".stderr")).read_bytes()

def events_for(rc, out, success):
    need(rc == (0 if success else 101) and out.endswith(b"\n") and b"\r" not in out, "Cargo exit/framing")
    records = [strict(line) for line in out.splitlines()]
    need(all(type(x) is dict and x.get("reason") in
             ("compiler-artifact", "compiler-message", "build-script-executed", "build-finished")
             for x in records), "Cargo event")
    terminals = [x for x in records if x["reason"] == "build-finished"]
    need(len(terminals) == 1 and terminals[0] is records[-1]
         and set(terminals[0]) == {"reason", "success"} and terminals[0]["success"] is success, "Cargo terminal")
    return records

def no_error(m):
    need(type(m) is dict and m.get("level") in ("warning", "note", "help", "failure-note")
         and type(m.get("children")) is list, "compiler error/message")
    for child in m["children"]:
        no_error(child)

def attribution(event, name, src, kind, label):
    t = event.get("target")
    package_id = event.get("package_id")
    root_uri = "path+" + root.as_uri()
    allowed = (root_uri + "#rquery-orm@" + package_version, root_uri + "#" + package_version)
    cargo_version = (e / "cargo-version.stdout").read_bytes()
    rec(label + "-package-id.json", dict(observed=package_id, allowed=allowed, root=str(root),
        pinned_name="rquery-orm", pinned_version=package_version,
        cargo_version_stdout_hex=cargo_version.hex(),
        cargo_version_sha256=hashlib.sha256(cargo_version).hexdigest()))
    need(type(t) is dict and t.get("name") == name and t.get("src_path") == str(src)
         and t.get("kind") == [kind] and t.get("crate_types") == ["bin"]
         and event.get("manifest_path") == str(root / "Cargo.toml")
         and root.name == "rquery-orm" and type(package_id) is str and package_id in allowed, "artifact/diagnostic attribution")
    return t

def primary_errors(rc, out, name, scratch, label, count):
    actual = []
    summaries = []
    for i, event in enumerate(events_for(rc, out, False)):
        if event["reason"] == "compiler-artifact":
            t = event.get("target")
            need(type(t) is dict and not (t.get("name") == name or t.get("src_path") == str(scratch)),
                 "successful target artifact on negative")
        if event["reason"] != "compiler-message":
            continue
        m = event.get("message")
        need(type(m) is dict and type(m.get("children")) is list and type(m.get("spans")) is list,
             "diagnostic schema")
        if m.get("level") != "error":
            no_error(m)
            continue
        attribution(event, name, scratch, "example", label + "-diag-" + str(i))
        for child in m["children"]:
            no_error(child)
        if (m.get("code") is None and not m["spans"] and not m["children"]
            and m.get("message") in (["aborting due to 1 previous error", "aborting due to previous error"]
                                     if count == 1 else ["aborting due to %d previous errors" % count])):
            summaries.append(i)
            continue
        spans = [s for s in m["spans"] if type(s) is dict and s.get("is_primary") is True]
        need(len(spans) == 1 and all(type(s) is dict and type(s.get("is_primary")) is bool for s in m["spans"]),
             "unique primary span")
        actual.append((m, spans[0], i))
    need(len(actual) == count and len(summaries) <= 1
         and (not summaries or summaries[0] > actual[-1][2]), "negative count/terminal summary")
    return actual

def d_oracle(rc, out, name, scratch, label, expected):
    actual = primary_errors(rc, out, name, scratch, label, len(expected))
    raw = scratch.read_bytes()
    lines = raw.decode("ascii").splitlines()
    for (m, span, _), want in zip(actual, expected):
        filename = str(scratch.relative_to(root))
        if "code" in want:
            # Compiler wording is not a contract. Require exact code and primary
            # source attribution to this isolated fixture's custom key or derive.
            code = m.get("code")
            line = span.get("line_start")
            need(type(code) is dict and code.get("code") == want["code"]
                 and span.get("file_name") in (filename, str(scratch))
                 and type(line) is int and 1 <= line <= len(lines)
                 and span.get("line_end") == line,
                 "exact Rust code/primary fixture source")
            text = lines[line-1]
            token = "Entity" if text.startswith("#[derive(Entity,") else "custom" if "#[column(custom =" in text else None
            need(token is not None, "Rust error not attributed to derive/custom")
            start = text.index(token) + 1
            end = start + len(token)
            byte_start = sum(len(x) + 1 for x in lines[:line-1]) + start - 1
            need(span.get("column_start") == start and span.get("column_end") == end
                 and span.get("byte_start") == byte_start and span.get("byte_end") == byte_start + len(token)
                 and span.get("text") == [{"text": text, "highlight_start": start, "highlight_end": end}],
                 "exact Rust primary token")
            continue
        need(m.get("message") == want["message"]
             and span.get("file_name") in (filename, str(scratch))
             and span.get("line_start") == span.get("line_end") == want["line"]
             and all(type(span.get(k)) is int and span[k] == want[k]
                     for k in ("column_start", "column_end", "byte_start", "byte_end"))
             and raw[want["byte_start"]:want["byte_end"]].decode("ascii") == want["primary_text"]
             and span.get("text") == [{"text": lines[want["line"]-1],
                  "highlight_start": want["column_start"], "highlight_end": want["column_end"]}],
             "exact D message/primary source")

def run_case(case, expected):
    global settled
    settled = False
    check_sources()
    label = "D-" + case
    name = "val_001_08a_ui_" + case
    src = root / "tests" / "val_001_08a_ui" / (case + ".rs")
    scratch = root / "examples" / (name + ".rs")
    need(scratch.parent.is_dir() and scratch.parent.resolve() == scratch.parent, "examples directory")
    raw = src.read_bytes()
    with scratch.open("xb") as f:
        f.write(raw)
    identity = pin(scratch)
    need((identity["bytes"], identity["sha256"]) == fixture_pins[str(src.relative_to(root))],
         "scratch copied")
    rec(label + "-fixture.json", dict(path=str(scratch), pin=identity))
    cause = None
    cleanup = None
    try:
        check_sources()
        rc, out, err = invoke(label, ["cargo", "check", "--locked", "--offline", "--example", name,
                                      "--message-format=json"])
        check_sources()
        need(pin(scratch) == identity, "scratch changed")
        d_oracle(rc, out, name, scratch, label, expected)
    except BaseException as ex:
        cause = type(ex).__name__ + ": " + str(ex)
    finally:
        try:
            need(settled and pin(scratch) == identity, "cleanup unavailable or scratch changed")
            check_sources()
            scratch.unlink()
            need(not scratch.exists() and not scratch.is_symlink(), "scratch remains")
            check_sources()
        except BaseException as ex:
            cleanup = type(ex).__name__ + ": " + str(ex)
        rec(label + "-outcome.json", dict(cause=cause, cleanup_error=cleanup))
    need(cause is None and cleanup is None, str((cause, cleanup)))
    print(case.upper() + " PASS (" + str(len(expected)) + " errors)", flush=True)

def main():
    global e, deadline, package_version, source_pins
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", type=P)
    args = parser.parse_args()
    if args.evidence_dir is None:
        e = P(tempfile.mkdtemp(prefix="rquery-custom-diagnostics-")).resolve()
    else:
        e = args.evidence_dir.absolute()
        need(e.resolve() == e and root not in e.parents and e != root, "evidence outside repository")
        e.mkdir(mode=0o700)
    print("custom diagnostics evidence:", e, flush=True)
    states = dict.fromkeys(diagnostics, "NotRun")
    status = "STOP"
    reason = "incomplete"
    try:
        need(len(diagnostics) == len(fixture_pins) == 29
             and sum(map(len, diagnostics.values())) == 29
             and sum("code" in v[0] for v in diagnostics.values()) == 7
             and sum("message" in v[0] for v in diagnostics.values()) == 22
             and set(fixture_pins) == {"tests/val_001_08a_ui/" + k + ".rs" for k in diagnostics},
             "diagnostic denominator")
        source_pins = {p: pin(root / p) for p in ("Cargo.toml", "Cargo.lock",
                       "rquery-orm-macros/Cargo.toml", "rquery-orm-macros/src/lib.rs")}
        package = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]
        need(package["name"] == "rquery-orm" and type(package["version"]) is str, "root package")
        package_version = package["version"]
        rec("source-pins.json", source_pins)
        check_sources()
        p = subprocess.run(["cargo", "-Vv"], cwd=root, capture_output=True, timeout=20)
        (e / "cargo-version.stdout").write_bytes(p.stdout)
        (e / "cargo-version.stderr").write_bytes(p.stderr)
        need(p.returncode == 0 and p.stdout and not p.stderr, "Cargo version")
        deadline = time.monotonic() + 480
        for case, expected in diagnostics.items():
            states[case] = "STOP_OR_INCOMPLETE"
            run_case(case, expected)
            states[case] = "MATCH"
        check_sources()
        need(all(x == "MATCH" for x in states.values()), "incomplete diagnostics")
        status = "MATCH"
        reason = "29 fixtures, 22 exact macro messages, 7 attributed Rust codes"
    except BaseException as ex:
        reason = type(ex).__name__ + ": " + str(ex)
    finally:
        rec("result.json", dict(status=status, reason=reason, states=states))
    if status != "MATCH":
        print("VAL-001-08a diagnostics STOP: " + reason, file=sys.stderr, flush=True)
        return 1
    print("VAL-001-08a diagnostics: 29/29 PASS, 22 macro messages, 7 Rust codes", flush=True)
    return 0

if __name__ == "__main__":
    sys.exit(main())
