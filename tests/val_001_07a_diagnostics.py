"""VAL-001-07a: 28 isolated compile-fail oracles (28 errors); no DB access."""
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
    "tests/val_001_07a_ui/d01a_bare_rule.rs": [
        217,
        "dfced31242c9867b2572fb7ac90b218a95536c816e3d8c746e51e22e6ee110af"
    ],
    "tests/val_001_07a_ui/d01b_non_string_rule.rs": [
        224,
        "174e2e72dd2e478a50bb894a875e6681145c033e3329de7e4cb4c7a1fa72a219"
    ],
    "tests/val_001_07a_ui/d01c_suffixed_rule.rs": [
        235,
        "e6405d81e572c03160fd60d736f477fb773ce7d2bd2dd9eec6b8f09893eb9e61"
    ],
    "tests/val_001_07a_ui/d02a_duplicate_rule.rs": [
        270,
        "bf93811dc3a8607578b19d4d329d8079d264116c9170e67fafe8a75f39070bc0"
    ],
    "tests/val_001_07a_ui/d03a_orphan_message.rs": [
        236,
        "5c37612f577150bb2343f6220abd4510038565946fe8b165f81b655bf5cc8f78"
    ],
    "tests/val_001_07a_ui/d03b_duplicate_message.rs": [
        283,
        "d9d3c3384e123718171681c42b75b6f3d5f69a8cbcf135c5b7af2915e104eccd"
    ],
    "tests/val_001_07a_ui/d04a_missing_trigger.rs": [
        229,
        "34bea07d0c866e347b39ea1c9d655622b24c4f1a37ae1df1e5239e2d9be27ce1"
    ],
    "tests/val_001_07a_ui/d04b_self_reference.rs": [
        227,
        "86d70c6458afb5f8f700beced53460af21d1607d5e59f33f981cdbc9b6c40560"
    ],
    "tests/val_001_07a_ui/d05a_relation_target.rs": [
        282,
        "9d7838f53ffa43eee837043fb22c60627b07d70f4191f30c6b7b0d23a56d98c9"
    ],
    "tests/val_001_07a_ui/d05b_relation_trigger.rs": [
        282,
        "f539ae5bd8d1e68b533fb6025b7738b849124f4eb0612ae9b5a208d35cc3bf90"
    ],
    "tests/val_001_07a_ui/d06a_non_string_target.rs": [
        226,
        "8fc0c0e36606e8fc66d6d365c37188c9ccffbe36f2ec073e6c5278a36c3c72a1"
    ],
    "tests/val_001_07a_ui/d06b_non_string_option_target.rs": [
        234,
        "023dff165ebb816ef7ef6995484e8f017214d563eb0e5a273d0536768cd04cfe"
    ],
    "tests/val_001_07a_ui/d07a_non_bool_trigger.rs": [
        228,
        "216fa88868edbc0b00171ef541db0fa1d866edf98be12c16ed8843c082da91cd"
    ],
    "tests/val_001_07a_ui/d07b_option_bool_trigger.rs": [
        237,
        "b390546d739d8c3cacc9e846a5a0d2194e0daf22e94f71a81136239f44c99e39"
    ],
    "tests/val_001_07a_ui/d08a_qualified_target.rs": [
        242,
        "fc5ffc74c563bff29a8b4be626a25ee1f813b9eb1ebed3eb135abcf9943fac78"
    ],
    "tests/val_001_07a_ui/d08b_alias_target.rs": [
        247,
        "32b96f24308456145a1ddca1cbc325b57a2ec55d037379bb49570a26ba94699a"
    ],
    "tests/val_001_07a_ui/d09a_qualified_trigger.rs": [
        245,
        "5f18bebe282aa30758bd8a34abca42af75aa63f5539e563d426aea925fe21fb2"
    ],
    "tests/val_001_07a_ui/d09b_alias_trigger.rs": [
        247,
        "b21ff2e301fc634b1d79d09d4bca52f401c88459177c9191e91991150cd13a9c"
    ],
    "tests/val_001_07a_ui/d10a_bad_message_shape.rs": [
        257,
        "cd9817c1577b735d527338dca225a18d56470d0c54fe2accf66bda34036baae0"
    ],
    "tests/val_001_07a_ui/d10b_bad_reference_syntax.rs": [
        235,
        "1349d59d1ab63e3da80be82fb131dc53cdb63f5bd477bfd7c70df403d0df27bc"
    ],
    "tests/val_001_07a_ui/d10c_suffixed_message.rs": [
        269,
        "72da002c94faf732ba6766c7909c53f7d3d8e1a314f7864a326c15562e3fe82d"
    ],
    "tests/val_001_07a_ui/d10d_raw_reference.rs": [
        231,
        "120a85a6e2d56d396ed2a84ebe3ad3559c1083a3acc655bc55549cc234591178"
    ],
    "tests/val_001_07a_ui/d01d_ambiguous_rule_comparison.rs": [
        231,
        "ee5bc47ab8847df6138d73d0811b35d713919e0e7dadab2a27c4450f11299682"
    ],
    "tests/val_001_07a_ui/d01e_ambiguous_rule_empty_rhs.rs": [
        227,
        "9e82e56b2cef1b2acfb697156e5519faf611c4017dbccd405c149e0ffff2f933"
    ],
    "tests/val_001_07a_ui/d01f_ambiguous_rule_literal_prefix.rs": [
        249,
        "5b82de3bf7aefde874b7ea5ccc71c01b5922d5e1965587a55fa27fac4d17a541"
    ],
    "tests/val_001_07a_ui/d10e_ambiguous_message_comparison.rs": [
        264,
        "dd3e0afc42a1e86271a02e633051c83822742b4b8cca31145cafc0538a28f6ae"
    ],
    "tests/val_001_07a_ui/d10f_ambiguous_message_empty_rhs.rs": [
        260,
        "1f064a0f838b2377ef35dbd93e60adcccdf6b9b40224952a7ca96d07a9222e5d"
    ],
    "tests/val_001_07a_ui/d10g_whitespace_reference.rs": [
        231,
        "7a818c2e9e353498c8216b28570235a4451ff5e7455b6843f0d056ae3e584ace"
    ]
}
fixture_pins = {path: tuple(value) for path, value in fixture_pins.items()}

diagnostics = {
    "d01a_bare_rule": [
        {
            "message": "required_when requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d01b_non_string_rule": [
        {
            "message": "required_when requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d02a_duplicate_rule": [
        {
            "message": "duplicate required_when",
            "line": 8,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 189,
            "byte_end": 202,
            "primary_text": "required_when"
        }
    ],
    "d03a_orphan_message": [
        {
            "message": "error_required_when requires required_when",
            "line": 7,
            "column_start": 14,
            "column_end": 33,
            "byte_start": 148,
            "byte_end": 167,
            "primary_text": "error_required_when"
        }
    ],
    "d03b_duplicate_message": [
        {
            "message": "duplicate error_required_when",
            "line": 7,
            "column_start": 68,
            "column_end": 87,
            "byte_start": 202,
            "byte_end": 221,
            "primary_text": "error_required_when"
        }
    ],
    "d04a_missing_trigger": [
        {
            "message": "required_when references an unknown field",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d04b_self_reference": [
        {
            "message": "required_when cannot reference its own field",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d05a_relation_target": [
        {
            "message": "required_when is not supported on relation fields",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d05b_relation_trigger": [
        {
            "message": "required_when cannot reference a relation field",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d06a_non_string_target": [
        {
            "message": "required_when requires String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d06b_non_string_option_target": [
        {
            "message": "required_when requires String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d07a_non_bool_trigger": [
        {
            "message": "required_when trigger requires bool",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d07b_option_bool_trigger": [
        {
            "message": "required_when trigger requires bool",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d08a_qualified_target": [
        {
            "message": "required_when requires String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d08b_alias_target": [
        {
            "message": "required_when requires String or Option<String>",
            "line": 8,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 168,
            "byte_end": 181,
            "primary_text": "required_when"
        }
    ],
    "d09a_qualified_trigger": [
        {
            "message": "required_when trigger requires bool",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d09b_alias_trigger": [
        {
            "message": "required_when trigger requires bool",
            "line": 8,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 166,
            "byte_end": 179,
            "primary_text": "required_when"
        }
    ],
    "d10a_bad_message_shape": [
        {
            "message": "error_required_when requires a string literal",
            "line": 7,
            "column_start": 41,
            "column_end": 60,
            "byte_start": 175,
            "byte_end": 194,
            "primary_text": "error_required_when"
        }
    ],
    "d10b_bad_reference_syntax": [
        {
            "message": "required_when requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d01c_suffixed_rule": [
        {
            "message": "required_when requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d10c_suffixed_message": [
        {
            "message": "error_required_when requires a string literal",
            "line": 7,
            "column_start": 41,
            "column_end": 60,
            "byte_start": 175,
            "byte_end": 194,
            "primary_text": "error_required_when"
        }
    ],
    "d10d_raw_reference": [
        {
            "message": "required_when requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d01d_ambiguous_rule_comparison": [
        {
            "message": "required_when requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d01e_ambiguous_rule_empty_rhs": [
        {
            "message": "required_when requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
        }
    ],
    "d01f_ambiguous_rule_literal_prefix": [
        {
            "message": "required_when requires a string literal",
            "line": 7,
            "column_start": 24,
            "column_end": 37,
            "byte_start": 158,
            "byte_end": 171,
            "primary_text": "required_when"
        }
    ],
    "d10e_ambiguous_message_comparison": [
        {
            "message": "error_required_when requires a string literal",
            "line": 7,
            "column_start": 41,
            "column_end": 60,
            "byte_start": 175,
            "byte_end": 194,
            "primary_text": "error_required_when"
        }
    ],
    "d10f_ambiguous_message_empty_rhs": [
        {
            "message": "error_required_when requires a string literal",
            "line": 7,
            "column_start": 41,
            "column_end": 60,
            "byte_start": 175,
            "byte_end": 194,
            "primary_text": "error_required_when"
        }
    ],
    "d10g_whitespace_reference": [
        {
            "message": "required_when requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 27,
            "byte_start": 148,
            "byte_end": 161,
            "primary_text": "required_when"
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
    name = "val_001_07a_ui_" + case
    src = root / "tests" / "val_001_07a_ui" / (case + ".rs")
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
        e = P(tempfile.mkdtemp(prefix="rquery-required-when-diagnostics-")).resolve()
    else:
        e = args.evidence_dir.absolute()
        need(e.resolve() == e and root not in e.parents and e != root, "evidence outside repository")
        e.mkdir(mode=0o700)
    print("required_when diagnostics evidence:", e, flush=True)
    states = dict.fromkeys(diagnostics, "NotRun")
    status = "STOP"
    reason = "incomplete"
    try:
        need(len(diagnostics) == len(fixture_pins) == 28
             and sum(map(len, diagnostics.values())) == 28
             and set(fixture_pins) == {"tests/val_001_07a_ui/" + k + ".rs" for k in diagnostics},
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
        reason = "28 fixtures, 28 exact errors"
    except BaseException as ex:
        reason = type(ex).__name__ + ": " + str(ex)
    finally:
        rec("result.json", dict(status=status, reason=reason, states=states))
    if status != "MATCH":
        print("VAL-001-07a diagnostics STOP: " + reason, file=sys.stderr, flush=True)
        return 1
    print("VAL-001-07a diagnostics: 28/28 PASS, 28 errors", flush=True)
    return 0

if __name__ == "__main__":
    sys.exit(main())
