"""VAL-001-05b isolated full matrix and protected regression receipts; no DB."""
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tomllib
import time

BASE = "c13759fa063c5e4ca2892cdc09bca7981c85d450"
BRANCH = "tmp/val-001-05b-strings-full-matrix"
FIXTURE = "tests/val_001_05b_behavior.rs"
MANIFEST = "tests/val_001_05b_matrix.json"
SELF = "tests/val_001_05b_matrix_ci.py"
WORKFLOW = ".github/workflows/ci.yml"
MACRO = "rquery-orm-macros/src/lib.rs"
BASE_MACRO = [63640, "470cd69283e7ef0e206f464f32daf2bed166eb02e8aa23750361a9e2b2318b1a"]
PINS = {
  "rquery-orm-macros/src/lib.rs": [
    70328,
    "5c42bb636ffe4927c499a715207240a49b8c7655304737e7e9c0095e81c3bdba"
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
STAGE_WORKFLOW = None  # reviewed inline pinfile, verified on activation
REVIEWED = None
REG_STATUS = {}
ROOT = Path.cwd().resolve()
E_ROOT = Path(os.environ["RUNNER_TEMP"]) / "val-001-05b-matrix-evidence"
GUARD_ONLY = sys.argv[1:] == ["--guard-only"]
E = E_ROOT / ("preflight" if GUARD_ONLY else "matrix")
DEADLINE = None
BUDGET_SECONDS = 4200
STOP_RESERVE_SECONDS = 90
NAME = "val_001_05b_behavior"
STATUS = {}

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

def remaining():
    left = DEADLINE-time.monotonic()-STOP_RESERVE_SECONDS
    need(left > 0, "overall monotonic work budget exhausted; STOP reserve preserved")
    return left

def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, timeout=min(30,remaining()))

def read_tree(rev):
    result = {}
    for entry in git("ls-tree", "-r", "-z", rev).split(b"\0"):
        if not entry:
            continue
        meta, path = entry.split(b"\t", 1)
        mode, kind, blob = meta.decode("ascii").split()
        key = path.decode("utf-8", "strict")
        need(key not in result and kind == "blob", "unexpected tree entry")
        result[key] = (mode, blob)
    return result

def tree_diff(left, right):
    return {p for p in left.keys() | right.keys() if left.get(p) != right.get(p)}

def guard(label):
    remaining()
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
    need(sorted(a) == sorted(["M\t" + WORKFLOW, "M\t" + MACRO, "A\t" + FIXTURE, "A\t" + SELF, "A\t" + MANIFEST, "A\ttests/val_001_05b_red.rs"] + ["A\t"+d["path"] for d in MATRIX["ordinary"]+MATRIX["hold"]])
         and b == ["M\t" + WORKFLOW], "tree scope")
    base_tree, stage_tree, head_tree = (read_tree(r) for r in (BASE, stage, head))
    expected_adds = {FIXTURE, SELF, MANIFEST, "tests/val_001_05b_red.rs"} | {
        d["path"] for d in MATRIX["ordinary"] + MATRIX["hold"]}
    need(len(expected_adds) == 56 and tree_diff(base_tree, stage_tree) ==
         expected_adds | {MACRO, WORKFLOW} and tree_diff(stage_tree, head_tree) == {WORKFLOW},
         "exact tree/mode scope")
    need(all(p not in base_tree and stage_tree[p][0] == head_tree[p][0] == "100644"
             for p in expected_adds), "added path mode")
    need(all(base_tree[p][0] == stage_tree[p][0] == head_tree[p][0] == "100644"
             for p in (MACRO, WORKFLOW)), "modified path mode")
    for path, pin in REVIEWED["files"].items():
        need(stage_tree[path] == head_tree[path] == ("100644", pin[2]), "reviewed blob " + path)
        work = ROOT / path
        need(work.resolve() == work and stat.S_ISREG(work.lstat().st_mode)
             and digest(work.read_bytes()) == pin[:2], "reviewed file " + path)
    for path,n,sha,blob in MATRIX["regressions"]["pins"]:
        need(base_tree[path] == ("100644", blob), "base protected blob " + path)
        if path != WORKFLOW:
            need(stage_tree[path] == head_tree[path] == ("100644",blob), "protected tree " + path)
            work=ROOT/path
            need(work.resolve()==work and stat.S_ISREG(work.lstat().st_mode)
                 and digest(work.read_bytes())==[int(n),sha], "protected worktree "+path)
    for rev in (BASE, stage, head):
        files = git("ls-tree", "-r", "--name-only", rev, "--", ".github/workflows").decode().splitlines()
        need(sorted(files) == [WORKFLOW, ".github/workflows/publish.yml"], "workflow inventory")
    need(digest(git("show", stage + ":" + WORKFLOW)) == STAGE_WORKFLOW[:2] and stage_tree[WORKFLOW][1] == STAGE_WORKFLOW[2], "stage workflow pin")
    for path, pin in PINS.items():
        if path == WORKFLOW:
            need(digest(git("show", BASE + ":" + path)) == pin, "base workflow pin")
            continue
        need(digest((ROOT / path).read_bytes()) == pin, "worktree pin " + path)
        need(digest(git("show", stage + ":" + path)) == pin
             and digest(git("show", head + ":" + path)) == pin, "stage/head pin " + path)
        if path == MACRO:
            need(digest(git("show", BASE + ":" + path)) == BASE_MACRO, "base macro pin")
        elif path != "tests/val_001_05b_red.rs":
            need(digest(git("show", BASE + ":" + path)) == pin, "base pin " + path)
    for path in (SELF, WORKFLOW):
        need((ROOT / path).read_bytes() == git("show", head + ":" + path), "head bytes " + path)
    status = git("status", "--porcelain=v1", "--untracked-files=all")
    need(status == b"", "dirty checkout")
    remaining()
    record(label + ".json", {"base": BASE, "stage": stage, "head": head, "scope_stage": a,
           "scope_activation": b, "workflow": digest((ROOT / WORKFLOW).read_bytes()),
           "runner": digest((ROOT / SELF).read_bytes()), "pins": PINS, "base_macro": BASE_MACRO,
           "run": os.environ["GITHUB_RUN_ID"], "job": os.environ["GITHUB_JOB"],
           "attempt": os.environ["GITHUB_RUN_ATTEMPT"], "root": str(ROOT),
           "status": status.decode(), "event": {k: event[k] for k in ("ref", "before", "after", "created", "deleted", "forced")}})

def run(label, argv, env, timeout, nested=False):
    import signal
    timeout = min(timeout, remaining())
    record(label+".argv.json", {"argv":argv,"cwd":str(ROOT),"effective_timeout":timeout,"nested_sessions":nested})
    settled=False
    rc=None
    cause=None
    try:
        with (E/(label+".stdout")).open("xb") as out, (E/(label+".stderr")).open("xb") as err:
            p=subprocess.Popen(argv,cwd=ROOT,env=env,stdin=subprocess.DEVNULL,stdout=out,stderr=err,start_new_session=True)
            deadline=time.monotonic()+timeout
            try:
                while p.poll() is None:
                    need(time.monotonic()<deadline,"timeout")
                    need(os.fstat(out.fileno()).st_size+os.fstat(err.fileno()).st_size<=32*1024*1024,"output limit")
                    time.sleep(.05)
                rc=p.returncode
            except BaseException:
                try: os.killpg(p.pid,signal.SIGKILL)
                except ProcessLookupError: pass
                p.wait(timeout=5)
                raise
            finally:
                try: os.killpg(p.pid,0)
                except ProcessLookupError: settled=p.poll() is not None
                record(label+".settlement.json",{"settled_group":settled,"scope":"outer_process_group_only","nested_settlement":"REQUIRES_INNER_RECEIPTS" if nested and p.returncode==0 else ("UNKNOWN_NESTED_STOP" if nested else "NOT_APPLICABLE"),"exit":p.returncode})
            need(settled,"unsettled process group")
        stdout=(E/(label+".stdout")).read_bytes()
        stderr=(E/(label+".stderr")).read_bytes()
        need(len(stdout)+len(stderr)<=32*1024*1024,"output limit")
        record(label+".exit.json",{"raw_exit":rc,"stdout":digest(stdout),"stderr":digest(stderr)})
        return subprocess.CompletedProcess(argv,rc,stdout,stderr)
    except BaseException as ex:
        record(label+".stop.json",{"cause":str(ex),"settled_group":settled,"nested_settlement":"UNKNOWN_NESTED_STOP" if nested else "NOT_APPLICABLE","scope":"outer_process_group_only"})
        raise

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
    ROOT_uri = "path+" + ROOT.as_uri()
    allowed = (ROOT_uri + "#rquery-orm@" + "0.1.0", ROOT_uri + "#" + "0.1.0")
    cargo_version = (E / "cargo-version.stdout").read_bytes()
    record(label + "-package-id.json", dict(observed=package_id, allowed=allowed, ROOT=str(ROOT),
        pinned_name="rquery-orm", pinned_version="0.1.0",
        cargo_version_stdout_hex=cargo_version.hex(),
        cargo_version_sha256=hashlib.sha256(cargo_version).hexdigest()))
    need(type(t) is dict and t.get("name") == name and t.get("src_path") == str(src)
         and t.get("kind") == [kind] and t.get("crate_types") == ["bin"]
         and event.get("manifest_path") == str(ROOT / "Cargo.toml")
         and ROOT.name == "rquery-orm" and type(package_id) is str and package_id in allowed, "artifact/diagnostic attribution")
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
        filename = str(scratch.relative_to(ROOT))
        need(m.get("message") == want["message"]
             and span.get("file_name") in (filename, str(scratch))
             and span.get("line_start") == span.get("line_end") == want["line"]
             and all(type(span.get(k)) is int and span[k] == want[k]
                     for k in ("column_start", "column_end", "byte_start", "byte_end"))
             and m.get("code") is None
             and span.get("text") == [{"text": lines[want["line"]-1],
                  "highlight_start": want["column_start"], "highlight_end": want["column_end"]}],
             "exact D message/primary source")


def runtime(binary,pin,name,env):
    need(digest(binary.read_bytes())==pin,"binary before")
    p=run("B-"+name,[str(binary),name,"--exact","--nocapture","--test-threads=1"],env,60)
    need(digest(binary.read_bytes())==pin,"binary after")
    expected=(r"\nrunning 1 test\ntest "+re.escape(name)+r" \.\.\. ok\n\n"
        r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; 61 filtered out; finished in [0-9]+\.[0-9]{2}s\n\n")
    need(p.returncode==0 and not p.stderr and re.fullmatch(expected,p.stdout.decode("utf-8")) is not None,"behavior mismatch "+name)

def diagnostic(d,env):
    name="val_001_05b_ui_"+d["id"].lower()
    src=ROOT/d["path"]
    scratch=ROOT/"examples"/(name+".rs")
    raw=src.read_bytes()
    need(scratch.parent.resolve()==scratch.parent and scratch.parent.is_dir(),"scratch parent")
    with scratch.open("xb") as f: f.write(raw)
    st=scratch.lstat()
    identity=(st.st_dev,st.st_ino,st.st_mode)
    label=d["id"]
    record(label+".scratch.json",{"path":str(scratch),"identity":identity,"pin":digest(raw)})
    # No cleanup after uncertain process settlement.
    try:
        p=run(label,["cargo","check","--locked","--example",name,"--message-format=json"],env,120)
    except BaseException as ex:
        record(label+".scratch-outcome.json",{"primary":str(ex),"settlement":"UNCONFIRMED","cleanup":"NOT_ATTEMPTED"})
        raise
    cause=None
    cleanup=None
    settled_pin=None
    absent=False
    try:
        st=scratch.lstat()
        need((st.st_dev,st.st_ino,st.st_mode)==identity and scratch.read_bytes()==raw,"scratch changed")
        settled_pin={"identity":identity,"pin":digest(scratch.read_bytes())}
        w=dict(d["span"],message=d["message"],line=d["span"]["line_start"])
        d_oracle(p.returncode,p.stdout,name,scratch,label,[w])
    except BaseException as ex:
        cause=type(ex).__name__+": "+str(ex)
    finally:
        try:
            st=scratch.lstat()
            need((st.st_dev,st.st_ino,st.st_mode)==identity and scratch.read_bytes()==raw,"cleanup identity mismatch")
            scratch.unlink()
            absent=not scratch.exists() and not scratch.is_symlink()
            need(absent,"scratch remains")
        except BaseException as ex:
            cleanup=type(ex).__name__+": "+str(ex)
        record(label+".scratch-outcome.json",{"primary":cause,"settled_identity_pin":settled_pin,
            "cleanup":cleanup,"owned_unlink_and_absence":absent,
            "stderr_reconciliation":"INDEPENDENT_RAW_REVIEW_REQUIRED"})
    need(cause is None and cleanup is None and absent,"diagnostic/cleanup "+str((cause,cleanup)))


def regression_pins():
    rows = MATRIX["regressions"]["pins"]
    need(len(rows) == 56 and len({r[0] for r in rows}) == 56
         and sum(r[0] != WORKFLOW for r in rows) == 55, "regression pin census")
    for path,n,sha,blob in rows:
        raw = git("show", BASE+":"+path)
        need(digest(raw) == [int(n),sha] and
             hashlib.sha1(b"blob "+str(len(raw)).encode()+b"\0"+raw).hexdigest() == blob,
             "base regression pin "+path)
        if path != WORKFLOW:
            p=ROOT/path
            need(p.resolve()==p and stat.S_ISREG(p.lstat().st_mode)
                 and digest(p.read_bytes())==[int(n),sha], "protected "+path)

def regressions(env):
    regression_pins()
    inv = MATRIX["regressions"]
    need(sum(map(len,inv["targets"].values())) + sum(map(len,inv["diagnostics"].values())) == 220,
         "220 denominator")
    for target,names in inv["targets"].items():
        label = "reg-"+target
        for n in names: REG_STATUS[target+":"+n]="Started"
        p = run(label, ["cargo","test","--locked","--test",target,"--","--test-threads=1"],env,900)
        out=p.stdout.decode("utf-8","strict")
        observed=re.findall(r"(?m)^test ([A-Za-z0-9_]+) \.\.\. (.*)$",out)
        need(p.returncode==0 and sorted(observed)==sorted((n,"ok") for n in names), "regression roster "+target)
        summary=r"(?m)^test result: ok\. "+str(len(names))+r" passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in [0-9]+\.[0-9]{2}s$"
        need(len(re.findall(summary,out))==1,"regression summary "+target)
        need(not re.search(r"(?im)^\s*(error(?:\[[^]]+\])?:|thread .*panicked|fatal:)",p.stderr.decode("utf-8","strict")),
             "regression stderr "+target)
        guard("reg-post-"+target)
        for n in names: REG_STATUS[target+":"+n]="MATCH"
        record(label+".inventory.json",{"expected":names,"observed":observed,"classification":"MATCH"})
    summaries={"02a":"VAL-001-02a diagnostics: 26/26 PASS","03a":"VAL-001-03a diagnostics: 18/18 PASS",
               "05a":"VAL-001-05a diagnostics: 43/43 PASS, 44 errors"}
    for group,ids in inv["diagnostics"].items():
        label="reg-diag-"+group
        for n in ids: REG_STATUS[group+":"+n]="Started"
        argv=[sys.executable,"tests/val_001_"+group+"_diagnostics.py"]
        if group=="05a":
            argv.extend(["--evidence-dir",str(E/"legacy-05a-diagnostics")])
        p=run(label,argv,env,900,nested=(group=="05a"))
        if group=="05a" and p.returncode!=0:
            record("reg-diag-05a-nested-stop.json",{"classification":"UNKNOWN_NESTED_SETTLEMENT_STOP","exit":p.returncode})
            raise RuntimeError("05a abnormal outer exit; nested settlement unknown; no next case or cleanup")
        out=p.stdout.decode("utf-8","strict").splitlines()
        candidates=[line for line in out if re.fullmatch(r"[CD][0-9]{2}[A-Z]* (?:PASS|STOP|FAIL).*",line)]
        expected=inv["diagnostic_rows"][group]
        need(p.returncode==0 and candidates==expected and
             [line for line in out if line.startswith("VAL-001-"+group+" diagnostics:")]==[summaries[group]],
             "historical oracle exact roster "+group)
        need([line.split()[0] for line in expected]==ids,"manifest diagnostic IDs "+group)
        if group=="05a":
            inner=E/"legacy-05a-diagnostics"
            exits=[]
            for n in ids:
                label_inner="D-"+n.lower()
                rc=strict((inner/(label_inner+"-exit.json")).read_bytes())
                outcome=strict((inner/(label_inner+"-outcome.json")).read_bytes())
                need(rc["raw_exit"]==101 and rc["cause"] is None and rc["settled"] is True
                     and outcome["cause"] is None and outcome["cleanup_error"] is None,
                     "05a nested receipt "+n)
                need(all((inner/(label_inner+suffix)).is_file() for suffix in
                         (".stdout",".stderr","-fixture.json","-argv.json")), "05a raw receipt "+n)
                exits.append({"id":n,"exit":rc,"outcome":outcome})
            result=strict((inner/"result.json").read_bytes())
            need(result["status"]=="MATCH" and
                 result["states"]=={n.lower():"MATCH" for n in ids},"05a inner result")
            record("reg-diag-05a-inner-settlement.json",{"states":exits,"classification":"INNER_RECEIPTS_PRESENT_PENDING_INDEPENDENT_REVIEW"})
        guard("reg-post-diag-"+group)
        for n in ids: REG_STATUS[group+":"+n]="MATCH"
        record(label+".inventory.json",{"expected":expected,"observed":candidates,"summary":summaries[group],
                                        "classification":"MATCH_PENDING_INDEPENDENT_RECEIPT_REVIEW"})
    need(len(REG_STATUS)==220 and set(REG_STATUS.values())=={"MATCH"},"regression result census")
    record("regression-result.json",{"classification":"220_MATCH_PENDING_INDEPENDENT_RECEIPT_REVIEW","status":REG_STATUS})

def main():
    global MATRIX,STAGE_WORKFLOW,REVIEWED,DEADLINE
    need(os.name=="posix" and sys.argv[1:] in ([],["--guard-only"]),"POSIX/arguments")
    clock=E_ROOT/"clock.json"
    if GUARD_ONLY:
        E_ROOT.mkdir(mode=0o700,exist_ok=False)
        start=time.monotonic()
        with clock.open("x",encoding="utf-8") as f:
            json.dump({"start":start,"run":os.environ["GITHUB_RUN_ID"],"attempt":os.environ["GITHUB_RUN_ATTEMPT"],"job":os.environ["GITHUB_JOB"]},f)
    else:
        need(E_ROOT.resolve()==E_ROOT and clock.is_file() and not clock.is_symlink(),"preflight receipt missing")
        old=strict(clock.read_bytes());start=old["start"]
        need(old["run"]==os.environ["GITHUB_RUN_ID"] and old["attempt"]==os.environ["GITHUB_RUN_ATTEMPT"] and old["job"]==os.environ["GITHUB_JOB"] and type(start) in (int,float) and 0<=start<=time.monotonic(),"preflight clock identity")
    DEADLINE=start+BUDGET_SECONDS
    remaining()
    MATRIX=strict((ROOT/MANIFEST).read_bytes())
    need(len(MATRIX["behavior"]["selectors"])==62 and len(set(MATRIX["behavior"]["selectors"]))==62 and len(MATRIX["ordinary"])==46 and len(MATRIX["hold"])==6,"denominator")
    # External reviewed manifest of all stage/activation pins is mandatory.
    # Not supplied by this partial packet: fail before any build.
    pinfile=Path(os.environ["MATRIX_REVIEWED_PINS"])
    need(pinfile.is_absolute() and pinfile.resolve()==pinfile and ROOT not in pinfile.parents,
         "reviewed external pinfile")
    pinbytes=pinfile.read_bytes()
    need(digest(pinbytes)[1]==os.environ["MATRIX_REVIEWED_PINS_SHA256"],"reviewed pinfile digest")
    REVIEWED=strict(pinbytes)
    need(set(REVIEWED)=={"schema","stage_workflow","files"} and REVIEWED["schema"]=="matrix-pins-v1",
         "reviewed pinfile schema")
    STAGE_WORKFLOW=REVIEWED["stage_workflow"]
    paths=[FIXTURE,MANIFEST,SELF]+[d["path"] for d in MATRIX["ordinary"]+MATRIX["hold"]]
    need(len(paths)==55 and set(paths)==set(REVIEWED["files"]),"reviewed file census")
    for path in paths:
        pin=REVIEWED["files"][path]
        need(digest((ROOT/path).read_bytes())==pin[:2],"reviewed pin "+path)
    need(MATRIX["behavior"]["pin"]==REVIEWED["files"][FIXTURE],"behavior pin")
    E.mkdir(mode=0o700,exist_ok=False)
    if GUARD_ONLY:
        guard("pretoolchain")
        regression_pins()
        record("preflight.json",{"status":"GUARD_ONLY_MATCH","deadline":DEADLINE,"stop_reserve_seconds":STOP_RESERVE_SECONDS})
        return
    need((E_ROOT/"preflight"/"preflight.json").is_file(),"guard-only required")
    STATUS.update({n:"NotRun" for n in MATRIX["behavior"]["selectors"]})
    STATUS.update({d["id"]:"NotRun" for d in MATRIX["ordinary"]})
    STATUS.update({d["id"]:"HOLD_NotRun" for d in MATRIX["hold"]})
    REG_STATUS.update({target+":"+n:"NotRun" for target,names in MATRIX["regressions"]["targets"].items() for n in names})
    REG_STATUS.update({group+":"+n:"NotRun" for group,ids in MATRIX["regressions"]["diagnostics"].items() for n in ids})
    need(len(REG_STATUS)==220,"regression census")
    env=dict(os.environ,CARGO_TERM_COLOR="never",LC_ALL="C",RUST_BACKTRACE="0")
    target=Path(os.environ["RUNNER_TEMP"])/"val-001-05b-matrix-target"
    try:
        guard("prebuild")
        regression_pins()
        target.mkdir(mode=0o700,exist_ok=False)
        env["CARGO_TARGET_DIR"]=str(target)
        for tool in ("cargo","rustc"):
            p=run(tool+"-version",[tool,"-Vv"],env,30)
            need(p.returncode==0 and p.stdout and not p.stderr,"tool identity")
        binary,pin=compile_target(env,target)
        guard("postbuild")
        for n in MATRIX["behavior"]["selectors"]:
            STATUS[n]="Started"
            runtime(binary,pin,n,env)
            guard("post-"+n)
            STATUS[n]="MATCH"
        for d in MATRIX["ordinary"]:
            STATUS[d["id"]]="Started"
            diagnostic(d,env)
            guard("post-"+d["id"])
            STATUS[d["id"]]="MATCH"
        regressions(env)
        record("result.json",{"classification":"108_MATCH_6_HOLD_220_MATCH_PENDING_REVIEW","status":STATUS,"regressions":REG_STATUS})
    except BaseException as ex:
        record("stop.json",{"classification":"STOP","reason":str(ex),"status":STATUS,"regressions":REG_STATUS})
        raise
if __name__=="__main__":
    main()
