"""LINQ04a: 3 compile-positive and 15 attributed compile-negative oracles; no DB.
Historical base c8919e3608c72e848fe1228193902ad094763708; GREEN base
c8189c446d3fb21155fb04815c852b8c70062eb1 adds only five reviewed Markdown files.
The 22 RED test paths remain frozen. Runtime/compiler results are NotRun until CI.
"""
import argparse
import hashlib
import json
import os
import re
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
    "tests/linq04a_ui/c01_order_column.rs": [
        49,
        "a14f444caf74f88a460f4bab7ed7c5fe562e7b0be3309b6f9f2fbca0d7f474c7"
    ],
    "tests/linq04a_ui/c01_order_columns_trait.rs": [
        50,
        "452cfa87151e2f2b93ea4eb9ce5a316a53934c0ec319052c008f6f42de901cd4"
    ],
    "tests/linq04a_ui/c01_order_columns_macro.rs": [
        44,
        "dcc6ea981d7bcdf2978e41cd4eb2a67edc7fc5afba0979db9a9ab82c6d5347d9"
    ],
    "tests/linq04a_ui/c02_accessor_unknown.rs": [
        293,
        "14c8796b818c8bffbee8a2d420abf32ac87e6e20557fb3e7f2894ccbbb8d780b"
    ],
    "tests/linq04a_ui/c02_macro_unknown.rs": [
        299,
        "4188aa2dd9b231bfcfc5cf84e0d1462d11c866e747375f99b9a7372920893db7"
    ],
    "tests/linq04a_ui/c02_empty_macro.rs": [
        290,
        "c76b7d8fa683b33f544e33334daf85eb897a405b9ea99f320ad7782a009a79cc"
    ],
    "tests/linq04a_ui/c02_invalid_expression.rs": [
        304,
        "a0b8c7164ac4277da624ed560476d52fca5dfdb2226ccc9c7cbf171f4e59bc22"
    ],
    "tests/linq04a_ui/c02_qualified_type.rs": [
        303,
        "0c1e790ebb76b68339d96b9988cc496b77958fb40d22ff7e0c508970c7f8f4d6"
    ],
    "tests/linq04a_ui/c03_wrong_entity.rs": [
        457,
        "427c8ea72a126ffa936a01ddd34a5904e019580f76fa2a408984ad968aad01de"
    ],
    "tests/linq04a_ui/c03_mixed_array.rs": [
        483,
        "cee01d9810d6a8059469057af5ac8022b2e580741ca821e0624fe1d9ddadb610"
    ],
    "tests/linq04a_ui/c03_raw_str.rs": [
        452,
        "ae327f73882a8b536007e1fd79e16ce484fcfa2987752382fcfa2f399b9a1978"
    ],
    "tests/linq04a_ui/c03_expr.rs": [
        458,
        "0db277d5031f99919e935e73a6215a50e4ce18e3e2479990dd3c28c2e7ebdca0"
    ],
    "tests/linq04a_ui/c03_vec.rs": [
        466,
        "c9f58312e95b8c32c568ec514567804091b93ad9e67f54d35961fbfc7b68eb82"
    ],
    "tests/linq04a_ui/c03_legacy_associated_const.rs": [
        452,
        "53c26c1b33d6569c0e356f8dbd59a48c7d9b4ed626c68921b2dba65afb115be7"
    ],
    "tests/linq04a_ui/c04_private_field.rs": [
        459,
        "b8cd52af67d51eae1cd8df7a1645c67e4c0316c957503f9094572a58da7e9167"
    ],
    "tests/linq04a_ui/c04_relation_accessor.rs": [
        481,
        "6a5df76a9c32fa7a83e7b940b7652b9f9919ead8d905a7ae6cd3194b9a8955ec"
    ],
    "tests/linq04a_ui/c05_dualquery.rs": [
        489,
        "cbb3e65519944f73042fa1fdf1ecaf0569d6cab5a5e12f181d8fb673c0490ddd"
    ],
    "tests/linq04a_ui/c05_manual_constructor.rs": [
        340,
        "dc9354e8bf78e4a79bb6f82c84577e85afa718522454dc37948f540b4e9ec521"
    ]
}
fixture_pins = {path: tuple(value) for path, value in fixture_pins.items()}

diagnostics = {'c01_order_column': {'success': True}, 'c01_order_columns_trait': {'success': True}, 'c01_order_columns_macro': {'success': True}, 'c02_accessor_unknown': {'success': False, 'line': 9, 'max_errors': 1, 'codes': ['E0609']}, 'c02_macro_unknown': {'success': False, 'line': 9, 'max_errors': 2, 'codes': ['E0609', 'E0599']}, 'c02_empty_macro': {'success': False, 'line': 9, 'max_errors': 1, 'message_pattern': 'unexpected end of macro invocation|no rules expected.*'}, 'c02_invalid_expression': {'success': False, 'line': 9, 'max_errors': 1, 'message_pattern': 'no rules expected.*'}, 'c02_qualified_type': {'success': False, 'line': 9, 'max_errors': 1, 'message_pattern': 'no rules expected.*'}, 'c03_wrong_entity': {'success': False, 'line': 12, 'max_errors': 2, 'codes': ['E0277', 'E0308']}, 'c03_mixed_array': {'success': False, 'line': 12, 'max_errors': 1, 'codes': ['E0308']}, 'c03_raw_str': {'success': False, 'line': 12, 'max_errors': 1, 'codes': ['E0277']}, 'c03_expr': {'success': False, 'line': 12, 'max_errors': 1, 'codes': ['E0277']}, 'c03_vec': {'success': False, 'line': 12, 'max_errors': 1, 'codes': ['E0277']}, 'c03_legacy_associated_const': {'success': False, 'line': 12, 'max_errors': 1, 'codes': ['E0277']}, 'c04_private_field': {'success': False, 'line': 15, 'max_errors': 1, 'codes': ['E0616']}, 'c04_relation_accessor': {'success': False, 'line': 16, 'max_errors': 1, 'codes': ['E0609']}, 'c05_dualquery': {'success': False, 'line': 14, 'max_errors': 1, 'codes': ['E0599']}, 'c05_manual_constructor': {'success': False, 'line': 10, 'max_errors': 2, 'codes': ['E0451']}}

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

def d_oracle(rc, out, name, scratch, label, expected):
    records = events_for(rc, out, expected["success"])
    actual = []
    summaries = []
    artifacts = []
    lines = scratch.read_text(encoding="ascii").splitlines()
    filename = str(scratch.relative_to(root))
    for i, event in enumerate(records):
        if event["reason"] == "compiler-artifact":
            t = event.get("target")
            need(type(t) is dict, "artifact schema")
            if t.get("name") == name or t.get("src_path") == str(scratch):
                attribution(event, name, scratch, "example", label + "-artifact-" + str(i))
                artifacts.append(i)
            continue
        if event["reason"] != "compiler-message":
            continue
        msg = event.get("message")
        need(type(msg) is dict and type(msg.get("children")) is list and type(msg.get("spans")) is list,
             "diagnostic schema")
        if msg.get("level") != "error":
            no_error(msg)
            continue
        attribution(event, name, scratch, "example", label + "-diag-" + str(i))
        for child in msg["children"]:
            no_error(child)
        if msg.get("code") is None and not msg["spans"] and not msg["children"] and msg.get("message") in (
                "aborting due to 1 previous error", "aborting due to previous error",
                "aborting due to 2 previous errors"):
            summaries.append(i)
            continue
        need(not expected["success"], "compile-positive emitted an error")
        code = msg.get("code")
        if "codes" in expected:
            need(type(code) is dict and code.get("code") in expected["codes"], "unexpected compiler error code")
        else:
            need(code is None and type(msg.get("message")) is str
                 and re.fullmatch(expected["message_pattern"], msg["message"]) is not None,
                 "unexpected macro syntax diagnostic")
        spans = msg["spans"]
        need(all(type(s) is dict and type(s.get("is_primary")) is bool for s in spans), "span schema")
        primary = [s for s in spans if s["is_primary"]]
        need(1 <= len(primary) <= 2, "primary source count")
        for span in primary:
            line = expected["line"]
            need(span.get("file_name") in (filename, str(scratch))
                 and span.get("line_start") == span.get("line_end") == line,
                 "primary fixture operation attribution")
            text = lines[line-1]
            a,z = span.get("column_start"),span.get("column_end")
            need(type(a) is int and type(z) is int and 1 <= a <= z <= len(text)+1,
                 "primary fixture span range")
            byte_start = sum(len(x)+1 for x in lines[:line-1]) + a - 1
            need(span.get("byte_start")==byte_start and span.get("byte_end")==byte_start+z-a
                 and span.get("text")==[{"text":text,"highlight_start":a,"highlight_end":z}],
                 "primary fixture span bytes")
        actual.append(i)
    if expected["success"]:
        need(len(artifacts)==1 and not actual and not summaries,"compile-positive artifact/count")
    else:
        need(not artifacts and 1 <= len(actual) <= expected["max_errors"]
             and len(summaries) <= 1 and (not summaries or summaries[0] > actual[-1]),
             "compile-negative count/terminal summary")

def run_case(case, expected):
    global settled
    settled = False
    check_sources()
    label = "D-" + case
    name = "linq04a_ui_" + case
    src = root / "tests" / "linq04a_ui" / (case + ".rs")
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
    print(case.upper() + " PASS (" + ("compile-positive" if expected["success"] else "attributed compile-negative") + ")", flush=True)

def main():
    global e, deadline, package_version, source_pins
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", type=P)
    args = parser.parse_args()
    if args.evidence_dir is None:
        e = P(tempfile.mkdtemp(prefix="rquery-typed-order-diagnostics-")).resolve()
    else:
        e = args.evidence_dir.absolute()
        need(e.resolve() == e and root not in e.parents and e != root, "evidence outside repository")
        e.mkdir(mode=0o700)
    print("typed order diagnostics evidence:", e, flush=True)
    states = dict.fromkeys(diagnostics, "NotRun")
    status = "STOP"
    reason = "incomplete"
    try:
        need(len(diagnostics) == len(fixture_pins) == 18
             and sum(x["success"] for x in diagnostics.values()) == 3
             and set(fixture_pins) == {"tests/linq04a_ui/" + k + ".rs" for k in diagnostics},
             "diagnostic denominator")
        source_pins = {p: pin(root / p) for p in ("Cargo.toml", "Cargo.lock",
                       "rquery-orm-macros/Cargo.toml", "rquery-orm-macros/src/lib.rs", "src/query.rs", "src/mapping.rs", "src/lib.rs")}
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
        reason = "18 fixtures, 3 compile-positive, 15 attributed compile-negative"
    except BaseException as ex:
        reason = type(ex).__name__ + ": " + str(ex)
    finally:
        rec("result.json", dict(status=status, reason=reason, states=states))
    if status != "MATCH":
        print("LINQ04a diagnostics STOP: " + reason, file=sys.stderr, flush=True)
        return 1
    print("LINQ04a diagnostics: 18/18 PASS, 3 compile-positive, 15 compile-negative", flush=True)
    return 0

if __name__ == "__main__":
    sys.exit(main())
