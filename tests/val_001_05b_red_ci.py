"""Conventional isolated functional RED only; temporary branch, no DB."""
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tomllib

BASE = "c13759fa063c5e4ca2892cdc09bca7981c85d450"
BRANCH = "tmp/val-001-05b-strings-functional-red-r2"
FIXTURE = "tests/val_001_05b_red.rs"
SELF = "tests/val_001_05b_red_ci.py"
WORKFLOW = ".github/workflows/ci.yml"
PINS = {
  "rquery-orm-macros/src/lib.rs": [
    63640,
    "470cd69283e7ef0e206f464f32daf2bed166eb02e8aa23750361a9e2b2318b1a"
  ],
  "Cargo.toml": [
    1350,
    "a113b5cd5780a4eb596e0c387759df1e57a99e09fad479229faad19486317419"
  ],
  "Cargo.lock": [
    59340,
    "61c1daedd8c4c1f170b2bbfeed52cf3a3d67479595852959b040fc89ada58b9d"
  ],
  ".github/workflows/ci.yml": [
    21722,
    "fa85f10117f9b6995c50dc8ff14eaa4d5b6e3f4316721985ddb14cb8cf284903"
  ],
  ".github/workflows/publish.yml": [
    1550,
    "71f8a6166430a1c0f54c8c29fca1baa26ac7b1fa45ac39703e21638df25e51f1"
  ],
  "rquery-orm-macros/Cargo.toml": [
    546,
    "1e5547e77ae6ec5767104819f01041a1b04e9bd6b2b860b44adb7b2096ebde1a"
  ],
  "tests/val_001_05b_red.rs": [
    2410,
    "5cbad5ca3be58716473ecfab5074606815bab548df6b0ce9c2595bf156c27a46"
  ]
}
STAGE_WORKFLOW = [21795, "8b4d18dfe113844e88eb498de64ba50a0a9cbe7af6a53b038c9a34db87ca9db9"]
ROOT = Path.cwd().resolve()
E = Path(os.environ["RUNNER_TEMP"]) / "val-001-05b-red-evidence"
NAME = "val_001_05b_red"
STATUS = {name: "NotRun" for name in ("cs", "ce", "cc", "rs", "re", "rc")}

def need(ok, why):
    if not ok:
        raise RuntimeError(why)

def digest(b):
    return [len(b), hashlib.sha256(b).hexdigest()]

def write(name, data):
    with (E / name).open("xb") as f:
        f.write(data)

def record(name, obj):
    write(name, (json.dumps(obj, sort_keys=True, indent=2) + "\n").encode())

def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)

def guard(label):
    head = git("rev-parse", "HEAD").decode().strip()
    p = git("rev-list", "--parents", "-n", "1", head).decode().split()
    need(len(p) == 2 and p[0] == head, "activation not single-parent")
    stage = p[1]
    need(git("rev-list", "--parents", "-n", "1", stage).decode().split() == [stage, BASE],
         "stage not single-parent exact base")
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_bytes())
    need(os.environ["GITHUB_REPOSITORY"] == "LuigimonSoft/rquery-orm"
         and os.environ["GITHUB_EVENT_NAME"] == "push"
         and os.environ["GITHUB_REF"] == "refs/heads/" + BRANCH
         and os.environ["GITHUB_SHA"] == head
         and os.environ["GITHUB_RUN_ATTEMPT"] == "1"
         and event["ref"] == os.environ["GITHUB_REF"]
         and event["before"] == stage and event["after"] == head
         and event["created"] is False and event["deleted"] is False and event["forced"] is False,
         "wrong activation event")
    a = git("diff", "--name-status", "--no-renames", BASE, stage).decode().splitlines()
    b = git("diff", "--name-status", "--no-renames", stage, head).decode().splitlines()
    need(sorted(a) == sorted(["M\t" + WORKFLOW, "A\t" + FIXTURE, "A\t" + SELF])
         and b == ["M\t" + WORKFLOW], "tree scope")
    for rev in (BASE, stage, head):
        files = git("ls-tree", "-r", "--name-only", rev, "--", ".github/workflows").decode().splitlines()
        need(sorted(files) == [WORKFLOW, ".github/workflows/publish.yml"], "workflow inventory")
    need(digest(git("show", stage + ":" + WORKFLOW)) == STAGE_WORKFLOW, "stage workflow pin")
    for path, pin in PINS.items():
        if path == WORKFLOW:
            need(digest(git("show", BASE + ":" + path)) == pin, "base workflow pin")
            continue
        need(digest((ROOT / path).read_bytes()) == pin, "worktree pin " + path)
        need(digest(git("show", stage + ":" + path)) == pin
             and digest(git("show", head + ":" + path)) == pin, "stage/head pin " + path)
        if path != FIXTURE:
            need(digest(git("show", BASE + ":" + path)) == pin, "base pin " + path)
    for path in (SELF, WORKFLOW):
        need((ROOT / path).read_bytes() == git("show", head + ":" + path), "head bytes " + path)
    status = git("status", "--porcelain=v1", "--untracked-files=all")
    need(status == b"", "dirty checkout")
    record(label + ".json", {"base": BASE, "stage": stage, "head": head, "scope_stage": a,
           "scope_activation": b, "workflow": digest((ROOT / WORKFLOW).read_bytes()),
           "runner": digest((ROOT / SELF).read_bytes()), "pins": PINS,
           "run": os.environ["GITHUB_RUN_ID"], "job": os.environ["GITHUB_JOB"],
           "attempt": os.environ["GITHUB_RUN_ATTEMPT"], "root": str(ROOT),
           "status": status.decode(), "event": {k: event[k] for k in ("ref", "before", "after", "created", "deleted", "forced")}})

def run(label, argv, env, timeout):
    record(label + ".argv.json", {"argv": argv, "cwd": str(ROOT)})
    try:
        p = subprocess.run(argv, cwd=ROOT, env=env, stdout=subprocess.PIPE,
                           stderr=subprocess.PIPE, timeout=timeout, check=False)
    except subprocess.TimeoutExpired as ex:
        write(label + ".stdout", ex.stdout or b"")
        write(label + ".stderr", ex.stderr or b"")
        record(label + ".exit.json", {"raw_exit": None, "timeout": True})
        raise RuntimeError(label + " timeout; no further operation") from ex
    write(label + ".stdout", p.stdout)
    write(label + ".stderr", p.stderr)
    record(label + ".exit.json", {"raw_exit": p.returncode, "stdout": digest(p.stdout),
                                  "stderr": digest(p.stderr)})
    return p

def strict(line):
    def pairs(items):
        result = {}
        for k, v in items:
            need(k not in result, "duplicate JSON key")
            result[k] = v
        return result
    return json.loads(line, object_pairs_hook=pairs,
                      parse_constant=lambda x: (_ for _ in ()).throw(ValueError(x)))

def compile_target(env, target):
    p = run("build", ["cargo", "test", "--locked", "--test", NAME, "--no-run",
                      "--message-format=json"], env, 900)
    need(p.returncode == 0 and p.stdout.endswith(b"\n") and b"\r" not in p.stdout, "build exit/framing")
    rows = [strict(x) for x in p.stdout.splitlines()]
    need(all(type(x) is dict and x.get("reason") in
             ("compiler-artifact", "compiler-message", "build-script-executed", "build-finished") for x in rows),
         "Cargo JSON schema")
    terminals = [x for x in rows if x["reason"] == "build-finished"]
    need(len(terminals) == 1 and terminals[0] is rows[-1]
         and set(terminals[0]) == {"reason", "success"} and terminals[0]["success"] is True, "build terminal")
    def safe_message(m):
        need(type(m) is dict and m.get("level") in ("warning", "note", "help", "failure-note")
             and type(m.get("children")) is list, "compiler diagnostic")
        for child in m["children"]:
            safe_message(child)
    for x in rows:
        if x["reason"] == "compiler-message":
            safe_message(x.get("message"))
    # Cargo stderr is retained verbatim; reject recognized error/panic/fatal prefixes.
    # Full original stderr reconciliation is mandatory at independent admission.
    # This runtime check does not validate unknown terminal formats.
    err = p.stderr.decode("utf-8")
    need(not re.search(r"(?im)^\s*(error(?:\[[^]]+\])?:|thread .*panicked|fatal:)", err), "build stderr error")
    manifest = tomllib.loads((ROOT / "Cargo.toml").read_text())
    pkg = manifest["package"]
    need(pkg["name"] == "rquery-orm" and pkg["version"] == "0.1.0", "root package")
    uri = "path+" + ROOT.as_uri()
    ids = [uri + "#rquery-orm@0.1.0", uri + "#0.1.0"]
    artifacts = []
    for x in rows:
        if x["reason"] != "compiler-artifact":
            continue
        t = x.get("target")
        need(type(t) is dict, "artifact target")
        if t.get("name") == NAME or t.get("src_path") == str(ROOT / FIXTURE):
            need(t.get("name") == NAME and t.get("src_path") == str(ROOT / FIXTURE)
                 and t.get("kind") == ["test"] and t.get("crate_types") == ["bin"]
                 and x.get("manifest_path") == str(ROOT / "Cargo.toml")
                 and x.get("package_id") in ids and x.get("profile", {}).get("test") is True
                 and x.get("fresh") is False
                 and type(x.get("executable")) is str
                 and type(x.get("filenames")) is list
                 and all(type(f) is str for f in x["filenames"])
                 and x["filenames"].count(x["executable"]) == 1, "target attribution")
            artifacts.append(x)
    need(len(artifacts) == 1, "unique test executable")
    a = artifacts[0]
    binary = Path(a["executable"])
    need(str(binary) == a["executable"] and binary.is_absolute()
         and binary.resolve(strict=True) == binary
         and stat.S_ISREG(binary.lstat().st_mode)
         and binary.is_relative_to(target.resolve(strict=True))
         and os.access(binary, os.X_OK), "binary identity")
    pin = digest(binary.read_bytes())
    record("binary.json", {"event": a, "path": str(binary), "pin": pin, "allowed_package_ids": ids})
    return binary, pin

CASES = [
    ("cs", 67, None), ("ce", 77, None), ("cc", 87, None),
    ("rs", 37, "v has invalid prefix"), ("re", 47, "v has invalid suffix"),
    ("rc", 57, "v is missing required substring"),
]

def invoke(binary, pin, name, line, message, env):
    need(digest(binary.read_bytes()) == pin, "binary before " + name)
    p = run(name, [str(binary), name, "--exact", "--nocapture", "--test-threads=1"], env, 60)
    need(digest(binary.read_bytes()) == pin, "binary after " + name)
    out = p.stdout.decode("utf-8")
    err = p.stderr.decode("utf-8")
    need("\r" not in out + err, "unexpected CR")
    elapsed = r"[0-9]+\.[0-9]{2}s"
    if message is None:
        expected = (r"\nrunning 1 test\ntest " + name + r" \.\.\. ok\n\n"
                    r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in "
                    + elapsed + r"\n\n")
        need(p.returncode == 0 and re.fullmatch(expected, out) is not None and err == "", "control " + name)
    else:
        expected = (r"\nrunning 1 test\ntest " + name + r" \.\.\. FAILED\n\nfailures:\n\nfailures:\n    " + name +
                    r"\n\ntest result: FAILED\. 0 passed; 1 failed; 0 ignored; 0 measured; 5 filtered out; finished in "
                    + elapsed + r"\n\n")
        panic = (r"\nthread '" + name + r"'(?: \([0-9]+\))? panicked at " + re.escape(FIXTURE) + ":" + str(line) +
                 r":5:\nassertion " + re.escape(chr(96) + "left == right" + chr(96)) + r" failed: " + name.upper() +
                 r"\n  left: Ok\(\(\)\)\n right: " + re.escape('Err(["' + message + '"])') +
                 r"\nnote: run with " + re.escape(chr(96) + "RUST_BACKTRACE=1" + chr(96)) +
                 r" environment variable to display a backtrace\n")
        need(p.returncode == 101 and re.fullmatch(expected, out) is not None
             and re.fullmatch(panic, err) is not None, "causal RED " + name)

def main():
    if sys.argv == [SELF, "guard"]:
        E.mkdir(mode=0o700, exist_ok=False)
        try:
            guard("guard")
        except BaseException as ex:
            record("guard-stop.json", {"classification": "STOP", "reason": str(ex), "status": STATUS})
            raise
        return
    need(sys.argv == [SELF, "run"] and (E / "guard.json").is_file(), "guard missing")
    env = dict(os.environ, CARGO_TERM_COLOR="never", LC_ALL="C", RUST_BACKTRACE="0")
    target = E.parent / "val-001-05b-red-target"
    try:
        guard("prebuild")
        target.mkdir(mode=0o700, exist_ok=False)
        env["CARGO_TARGET_DIR"] = str(target)
        record("environment.json", {"cargo_target_dir": str(target), "CARGO_TERM_COLOR": "never",
                                    "LC_ALL": "C", "RUST_BACKTRACE": "0", "PATH": env["PATH"]})
        for tool in ("cargo", "rustc"):
            p = run(tool + "-version", [tool, "-Vv"], env, 30)
            need(p.returncode == 0 and p.stdout and not p.stderr, "tool identity " + tool)
        binary, pin = compile_target(env, target)
        guard("postbuild")
        for name, line, message in CASES:
            STATUS[name] = "Started"
            invoke(binary, pin, name, line, message, env)
            guard("post-" + name)
            STATUS[name] = "CONTROL_MATCH" if message is None else "CAUSAL_RED_MATCH"
        record("result.json", {"status": STATUS, "classification": "CAUSAL_RED_OBSERVED"})
        print("CAUSAL_RED_OBSERVED: 3 controls + 3 causal RED; zero GREEN credit", flush=True)
    except BaseException as ex:
        record("stop.json", {"status": STATUS, "classification": "STOP", "reason": str(ex)})
        raise

if __name__ == "__main__":
    main()
