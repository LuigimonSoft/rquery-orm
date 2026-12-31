"""VAL-001-05b permanent behavior and diagnostic receipts; no DB."""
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

ROOT = Path.cwd().resolve()
E = Path(sys.argv[1]).resolve()
NAME = "val_001_05b_behavior"
FIXTURE = "tests/val_001_05b_behavior.rs"
BUDGET_SECONDS = 4200
STOP_RESERVE_SECONDS = 90
DEADLINE = time.monotonic()+BUDGET_SECONDS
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
        stderr=p.stderr.decode("utf-8","strict")
        terminal='error: could not compile `rquery-orm` (example "'+name+'") due to 1 previous error'
        lines=stderr.splitlines()
        need(stderr.endswith("\n") and "\r" not in stderr and "\x1b" not in stderr
             and lines.count(terminal)==1 and lines[-1]==terminal,"exact Cargo stderr terminal")
        for line in lines[:-1]:
            need(not re.match(r"^\s*(?:error\b|fatal\b|panic\b|panicked\b|thread\b.*\bpanicked\b)",line,re.IGNORECASE),
                 "unexpected diagnostic stderr")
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



def main():
    need(len(sys.argv)==2 and os.name=="posix" and ROOT.name=="rquery-orm","integration invocation")
    need(ROOT not in E.parents and E!=ROOT,"external evidence")
    E.mkdir(mode=0o700,exist_ok=False)
    matrix=strict((ROOT/"tests/val_001_05b_matrix.json").read_bytes())
    need(digest((ROOT/"tests/val_001_05b_matrix.json").read_bytes())==[48554,"2d6a40cc27a450d8939f67c3e07fad5c3a4e90b9c398a3eb6650d58d2e9ad1d7"],"manifest pin")
    need(len(matrix["ordinary"])==46 and len(matrix["hold"])==6 and len(matrix["behavior"]["selectors"])==62,"roster")
    need({d["id"] for d in matrix["hold"]}=={"DS05","DS06","DE05","DE06","DC05","DC06"},"HOLD roster")
    pins = {"tests/val_001_05b_behavior.rs":[37547,"6e430fe7459b391b791a9d032869225fa286b0a84bd18dbe9b366c2dba88b2fd","5bbecc11538d08faf60efde052cf1cbeb7b120ce"],"tests/val_001_05b_matrix.json":[48554,"2d6a40cc27a450d8939f67c3e07fad5c3a4e90b9c398a3eb6650d58d2e9ad1d7","eae8ca5908ba86f40fad555ab80312cac7e58d91"],"tests/val_001_05b_ui/ds01.rs":[192,"56ed9a7e8f7846a5aeeb8dbb48723ebb86ff621d5a34b176fe3af9b933930bba","11c6e0126b466aca4517c4f0971bd493a6be4c34"],"tests/val_001_05b_ui/ds02.rs":[197,"37c50c3b8daf9752a321f73b12aec0f6824e97bb6d1fc150918ebc2ecc49b9e5","704a8e09b4f952e2a707cd461c15412c68b0f99b"],"tests/val_001_05b_ui/ds03.rs":[196,"d47cd891ac9816b3948f5d1efab40e1453bc0be76f5dfda90329d388cc2efe91","418d0da2d7c6385bd78e218dd658310c8623e808"],"tests/val_001_05b_ui/ds04.rs":[199,"20e617635eae058801c33e0444aeb8a7b587fd1f19921beb0e1703846c0a4d01","b81088e947486b1dbfc56c2f76cdb53e73202933"],"tests/val_001_05b_ui/ds07.rs":[217,"fe929732a887fd9118198cb140c9477efaea9ecb1d4c0c1cce671d2c70224a49","887675e89d5ab6c9a3d485964870dc2880dda6d4"],"tests/val_001_05b_ui/ds08.rs":[221,"ce74107920bb3afa08c8cd1eaaf01a2448919f7d0130c6e9e0e72c1139bd4915","e51e169046f540ce618dacb0e9be89e0fa6a8250"],"tests/val_001_05b_ui/ds09.rs":[217,"fbceb0cd5542e7e05ed23aa9ba8b5028c7c041142264b8297b95d4f4092d2624","ed3bb568645328402acd9d2d5b4d3c55e501f37c"],"tests/val_001_05b_ui/ds10.rs":[262,"d5950dc4398b5b0da72d45e16cfb94fd81eac3262c72b8eeaf68a20905f57082","53e026102132dbf5d425d745bf36981e8cd98ba1"],"tests/val_001_05b_ui/ds11.rs":[204,"63979f810ec097ce2462ad7791723f53245ff5346a052dcb36268b200900e63a","61b793e58175c44e5037b36fc2fbf60a05327a68"],"tests/val_001_05b_ui/ds12.rs":[195,"e62eddc1939a596cee7ba965259a111b176f886bc8b4ff5077251a7209a9e581","10ec7dfa34cb6f28cb67d7925fe0b78f147b4144"],"tests/val_001_05b_ui/ds13.rs":[214,"58d87ea608cacb887ab7cf4fa3fee784735ea62a9030400c95a7d49120b9ec51","ff915c3d6a31a3b1415ebca769908ddbce69ff3b"],"tests/val_001_05b_ui/ds14.rs":[211,"c8d5cdd614075bac1881894be0e79a36a0f2ddb6a41f6f1eebf44e6fe89bb4a3","0c4535878c182bd9ce727f01646bcca1344dc8a1"],"tests/val_001_05b_ui/ds15.rs":[251,"71c29db8e0b8d62f96dd1a2954134753f5f35ed88d797d3ad0e59a8e7b35608e","694db46368e48c9196b5819f11d95fdceae9051c"],"tests/val_001_05b_ui/ds16.rs":[966,"5f4e8de3ef4ba6acfb108c0279de8f8f2e7a47cc22a9a0c6dd3532c1401159b3","3cc8f1f0ecd4fbab9b695a08cd47d4ab5114c230"],"tests/val_001_05b_ui/de01.rs":[190,"64a55f85570c0ac49f9b91dd3677b5f7caa4ab61da158b63d97743b7bc7c812c","96580a15ccadbe7ded2b214611407dd846e2ed8a"],"tests/val_001_05b_ui/de02.rs":[195,"1bdf26d7e14b002a577a8bf7198cc058f1fd35296d186341e4599b212dac22bc","bd30edac015c9d18e96ba642be0e52975689fe7d"],"tests/val_001_05b_ui/de03.rs":[194,"3cd3b33aaf7484bdb2ade851a5bc90c61071e1893e04c7d1a06298b1b7129c20","62c26ec6407170adac82a3ce71910b061003cfd6"],"tests/val_001_05b_ui/de04.rs":[197,"e270ffeae21c3ae1cdf1ce99ff6cd5c619c4a435c0d61ec86ea69019f5747ed6","d19865349dc1aed9420df7d4dc20595592eba02e"],"tests/val_001_05b_ui/de07.rs":[213,"fadb768824757b0b0b21e92f48c539a9a010fa46cc64cf8ec7de7bdc5b6fbfa2","7bb5fff62dc183cc168910134cb37edd27d4078e"],"tests/val_001_05b_ui/de08.rs":[217,"8dbe8e4dbd06c10284e92fea8e94bfc2d3d750bf47195e5bef42252464d696b9","fb22f8b347c0aa5d397dd39786bea2b5eef5d09b"],"tests/val_001_05b_ui/de09.rs":[213,"1de148fc645aaaba2f30e74dc81527ac648698150215a387f5d32001bb67bcbd","be50661d945154b1f1a482bd03e86de97a986695"],"tests/val_001_05b_ui/de10.rs":[256,"9c1dd641c39b018105edc65dfa36ee6157b97ffa8f7ad89253a16c0f5bd1772a","b341ce66b9bcd8eda019fb19e94bb2e9f297a482"],"tests/val_001_05b_ui/de11.rs":[202,"5488a4f04809bc51b254d6619542d2a5492aa27e0b73c34d39fad2aa86158c0e","65dc8b2d31cee855bd705dce215d72d24f6d40cc"],"tests/val_001_05b_ui/de12.rs":[193,"8557063145b57851ca4b0b617d34c6f259018637ebe510ca5e0c9f27c07ce63d","9367cb782b77e8f3c261947605e0afa24ba75ad3"],"tests/val_001_05b_ui/de13.rs":[212,"bb3a8b568b38fa3e02b667018348b74f66d78f854d83cf5dd160cc042426bea7","ffd5dac75a5902e20902907c5cabff696cebdedd"],"tests/val_001_05b_ui/de14.rs":[209,"3e5f9d8f72e0dab3ecaf3d7682ab93a5fc608f5b61ac002871059f838a3a978c","2b1c2173f36bc059bde30803ff229f9ad7a1ae23"],"tests/val_001_05b_ui/de15.rs":[249,"085ad0e339335b1f8c51d95710394cdaefb7b676cc49ce861a43c81778be2653","7cb4f7a0ed5a15b6ee338edab9e3e12f290c2e21"],"tests/val_001_05b_ui/de16.rs":[964,"7e406fa5dc4f2a84942a589cd34d6082283346712340ab3fa9217250b14c5add","a2f80a0bd1c70118f34be4487fe34f343178c1d2"],"tests/val_001_05b_ui/dc01.rs":[189,"f94fe04307afd696d6e6700cb1b9cba241b588e0d99f2bbb15d69fd5cac956f8","960da5a441b096f6dcc2d43b351716d90ec1a252"],"tests/val_001_05b_ui/dc02.rs":[194,"c5b76da6a938b63c4626eda67d4d7aa9f79d67373ead40a0fda6f17766701df9","3e46fdf649dbf1f9fbe23350274850d5d95b6a37"],"tests/val_001_05b_ui/dc03.rs":[193,"29d37e55db7bef16f2b39e0a3cdc9281f5744fee7638b3b65c9ffe5e307e12bc","7b038e8d1c1c7521c1d535b7a161386fcc65dcd6"],"tests/val_001_05b_ui/dc04.rs":[196,"558e363194278ce41cf50dc08822438a71377b440264d013428bb39c9417ad8c","3c2c54ce2b027700cdb82ec2cdf9b72293514c45"],"tests/val_001_05b_ui/dc07.rs":[211,"85fb30afe8f323688e063396e4163eec01211a1c1fba686779a9db631aea6b16","e2ee2c522c8c8606ec7e878bf304a99f15a60996"],"tests/val_001_05b_ui/dc08.rs":[215,"b27e2286080f62020c475d55dc59b3127015ec3fd84f83899d41b22e5de99311","a7f3e4ccb5340f9c171e8ad4b9153eed3640c32b"],"tests/val_001_05b_ui/dc09.rs":[211,"a104cf90c29e55c661cd3154306b0ca127f4250aaa87e6661b5993b9b6062627","32209ead0b757d48ac2e5e7a9e6a5b6dd9724e3b"],"tests/val_001_05b_ui/dc10.rs":[253,"396407f28c10a21b0cd6a964c11e4f5b9d9380a2cac387dca028b090bb4e8663","56eec5630c0859d30c7e683ad98d2d4356064392"],"tests/val_001_05b_ui/dc11.rs":[201,"e0cd9013457293bccde5053efea33db1ec47dd1c240bd8f7cdb04a1f98f21912","9b86ad11ddfc1c1b7b782aad4c7f6b3a4772fbef"],"tests/val_001_05b_ui/dc12.rs":[192,"2c5f6a3f1b91b678dfc339030d75cf5b63c034e754d8015cfc3926a17963951e","a4990a2390e8965fdf4933c7061801e19e8d8591"],"tests/val_001_05b_ui/dc13.rs":[211,"f895eb449c50743131d43346ebf7833308c7b1e6ac667df7363fece17e19f569","9934e08dd0c2702c9f0d990ef404bf21ea18cb9c"],"tests/val_001_05b_ui/dc14.rs":[208,"3a7d1d0ab8a356260a36f03aa97176223ab67fb6233e4dc55fbcd499406c6f23","3de375a6b42726979bb9ed314d91e72c00840be0"],"tests/val_001_05b_ui/dc15.rs":[248,"14f030fb921a5e88ff16d409c437b48648cb41377b2f2eed8cb0a78d8292c23a","8b779e632b69c04ba5ca1f0f048a0266853b31a2"],"tests/val_001_05b_ui/dc16.rs":[963,"b8e8e585d6b89938d9051d0b03e04ecce3e37f6e39efe0fc37aeb7302a25f4f7","d1c09828ea126d8b938476dab8ca90427f23e3b5"],"tests/val_001_05b_ui/d17.rs":[216,"088ea2efe52a1be267cef446d420c36b88de1d9357a23f015a69cfc42ae14519","a5ad7cdd1b22a10a50282a3515449843d0fa3d45"],"tests/val_001_05b_ui/d18.rs":[251,"aa4ffe8cc2a991f814daec8c4940f6b8af36edecb40427143ba5f7da6a4fd37a","375da52ea675eac4b29de3c601e4d986bf22e456"],"tests/val_001_05b_ui/d19.rs":[979,"6e1d85f56ac344c89165e668496519064196b535f36dd9fc71c20523707fae3d","00ab0cf18eae75d977b07b693e39d8fef09d1f6d"],"tests/val_001_05b_ui/d20.rs":[224,"ed1d0e016c5d47e26c36980c364082834917397be0f961c8fde88421349420ab","49edc8bf072da4cd6133bb7f373b665cb90b4a32"]}
    for path,pin in pins.items():
        f=ROOT/path
        need(f.resolve()==f and stat.S_ISREG(f.lstat().st_mode) and digest(f.read_bytes())==pin[:2],"fixture pin "+path)
    env=dict(os.environ,CARGO_TERM_COLOR="never",LC_ALL="C",RUST_BACKTRACE="0")
    target=E.parent/"val-001-05b-integration-target"
    target.mkdir()
    env["CARGO_TARGET_DIR"]=str(target)
    states={n:"NotRun" for n in matrix["behavior"]["selectors"]}
    states.update({d["id"]:"NotRun" for d in matrix["ordinary"]})
    states.update({d["id"]:"HOLD_NotRun" for d in matrix["hold"]})
    try:
        for tool in ("cargo","rustc"):
            p=run(tool+"-version",[tool,"-Vv"],env,30)
            need(p.returncode==0 and p.stdout and not p.stderr,"tool identity")
        binary,pin=compile_target(env,target)
        for n in matrix["behavior"]["selectors"]:
            states[n]="Started"
            runtime(binary,pin,n,env)
            states[n]="MATCH"
        for d in matrix["ordinary"]:
            states[d["id"]]="Started"
            diagnostic(d,env)
            states[d["id"]]="MATCH"
        record("result.json",{"classification":"108_MATCH_6_HOLD_PENDING_REVIEW","states":states})
    except BaseException as ex:
        record("stop.json",{"cause":str(ex),"states":states})
        raise
if __name__=="__main__":
    main()
