"""VAL-001-06a: 40 isolated compile-fail oracles (40 errors); no DB access."""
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
    "tests/val_001_06a_ui/d01_bare.rs": [
        214,
        "e0dc511b170894e996fdc9b908260ea37f4f55079afa1514291d472a111f782f"
    ],
    "tests/val_001_06a_ui/d01_non_string.rs": [
        221,
        "b2f920864184497802d36b82107ca72a74bbd2185207b6aad520167baee1680b"
    ],
    "tests/val_001_06a_ui/d01_suffixed.rs": [
        228,
        "98abc729c00756a460cb17e154692d4b10aef99e98f6230e28860a5b83f4ee83"
    ],
    "tests/val_001_06a_ui/d01_ambiguous.rs": [
        224,
        "774d730852ec790c9764f139d952d3be2671b57420a55a323d278889e2ddb47c"
    ],
    "tests/val_001_06a_ui/d02_duplicate_same.rs": [
        250,
        "619f9de617bb87ef23bb12aee3ffc179cd9e884e28922308a4e2dddf6261bb24"
    ],
    "tests/val_001_06a_ui/d02_duplicate_across.rs": [
        256,
        "f8df992b9e5365892835951c5f7692a4707d41d2f6b07f419462cef740d95812"
    ],
    "tests/val_001_06a_ui/d03_orphan.rs": [
        230,
        "960e0d29bc93f5fb561b3057e595b171ebba5967f999016473a65c1dfc48bbca"
    ],
    "tests/val_001_06a_ui/d03_duplicate_message.rs": [
        286,
        "bf90f81c118138797f0c343814393a422cf9431b0058e23f997c84dd7fc2ef90"
    ],
    "tests/val_001_06a_ui/d04_non_string.rs": [
        273,
        "cb4a267bbace9fa2db0bfa7ceb1e10d403df6ac9e6b3f0e4b08decde37826511"
    ],
    "tests/val_001_06a_ui/d04_suffixed.rs": [
        285,
        "022493886155c2d9a59ba604f58512d12374f1d6238b36da2923d892b6294473"
    ],
    "tests/val_001_06a_ui/d04_ambiguous.rs": [
        277,
        "cec38ee9cc59c5dba7d4db0fabd609db431f977b7aa4a1313f328e911bbbe8bc"
    ],
    "tests/val_001_06a_ui/d05_raw.rs": [
        230,
        "3e500f9997a5d0c78678bb8df5f31f8def97e4adc27ff61cf74b0277e6c36162"
    ],
    "tests/val_001_06a_ui/d05_path.rs": [
        234,
        "fb72936278f8c3b0c62e8c041f80283e2f91cf6547d8e0354d8dbc2d92a678bc"
    ],
    "tests/val_001_06a_ui/d05_whitespace.rs": [
        230,
        "c9b75874640042e1718c9c29aa612c419a26da6d776d929fe586165f087b99e4"
    ],
    "tests/val_001_06a_ui/d05_empty.rs": [
        225,
        "4dc7ef1c77c56ab49caf50542f66f91f06701606572cb5a87478ba6cd5d477af"
    ],
    "tests/val_001_06a_ui/d06_self.rs": [
        220,
        "36df35623b26623e4c39d4d466a6df881741ded3b7c7f846f4c6c1f31d2dbdcd"
    ],
    "tests/val_001_06a_ui/d06_unknown.rs": [
        226,
        "8ad5ba3ba99f46b06db495de5bcfe629e4985a9f0985f28f848f19c4cfd866e5"
    ],
    "tests/val_001_06a_ui/d06_mapped_alias.rs": [
        256,
        "d3b3e7c96762615b573f85889516b3a381c14291333c61f83563a440720fdd1d"
    ],
    "tests/val_001_06a_ui/d07_lhs_relation.rs": [
        285,
        "44e30f57bacaffa1b3554baf91c38c2d0fc440774f4890377221cfa7d1222f1c"
    ],
    "tests/val_001_06a_ui/d07_rhs_relation.rs": [
        285,
        "567099b872966c63af30dbcfffb6a9084432da40c3f5289ab3d9b3e0efd1635d"
    ],
    "tests/val_001_06a_ui/d08_alias.rs": [
        240,
        "f01f6a026df3bbfc2ddfd48bdd70526db9837e1639dac392197fcb6a4f4ac301"
    ],
    "tests/val_001_06a_ui/d08_qualified.rs": [
        250,
        "49896c0d61ddd27051c3de70be8d805a4f62968eabc16014f7d88810fa87904d"
    ],
    "tests/val_001_06a_ui/d08_unsupported.rs": [
        218,
        "84c065cdf1294b7e39d52459c8887dfba18c4496671f949d04a0a76a667f5fa3"
    ],
    "tests/val_001_06a_ui/d08_ordered_string.rs": [
        228,
        "beeffcd9fa2d7b9654a4829edabdea5c95004693d78fb661f9c74316a72c1054"
    ],
    "tests/val_001_06a_ui/d08_ordered_bool.rs": [
        224,
        "224fcab4a64ce290dbfbbb8154381ddbb1c5bab79d2a73266be7a8043d950ff3"
    ],
    "tests/val_001_06a_ui/d09_alias.rs": [
        238,
        "4fd59b2042d40d3e855134bfca80560023c290fd3bb8a665b85821922f6f57c1"
    ],
    "tests/val_001_06a_ui/d09_qualified.rs": [
        234,
        "e8d143865d5a102028806e2dde9e19559ddaced372bfa9c1ec2bf2dba0275954"
    ],
    "tests/val_001_06a_ui/d09_unsupported.rs": [
        218,
        "01247f5e323ce3803de9cc315c5330fd3dc3577b3401c56f68058e9073fabfc3"
    ],
    "tests/val_001_06a_ui/d09_ordered_string.rs": [
        225,
        "50f5a18d93e48d369dc1d1d238fcd5be7aaf2832d597b9d22498a9997e718e0f"
    ],
    "tests/val_001_06a_ui/d09_ordered_bool.rs": [
        223,
        "5d8b0b948fa8dc4ba77dc6e65fd3f476fbd54c7222d8f2b687d9964190dba7cc"
    ],
    "tests/val_001_06a_ui/d10_i32_i64.rs": [
        230,
        "4d5cd651f4cb15e470f83249b953e89cf1067bf80c93b8ef7b76da7d494edbd4"
    ],
    "tests/val_001_06a_ui/d10_string_bool.rs": [
        230,
        "53259bb95c1e77b3731142b1ad6fec8a6a1124aaecfc75d0afad9d8895635cfa"
    ],
    "tests/val_001_06a_ui/d11_prior_custom.rs": [
        236,
        "9515b90dc060b7722881d8c0abd0615ce32e307e9eae8ecda27a0efb2af89aa1"
    ],
    "tests/val_001_06a_ui/d11_shape_before_duplicate.rs": [
        273,
        "e460f29354ccd7b2909820202cdc9e4e111c975333dae49c49daa3cfffed563c"
    ],
    "tests/val_001_06a_ui/d11_rule_before_message_shape.rs": [
        254,
        "01b6438887d4c3824b8d307c719def58d9f020665934f56156a889bcb98dbd3f"
    ],
    "tests/val_001_06a_ui/d11_operator_shape_order.rs": [
        248,
        "a43110f379d13b9cc30e5f60af1ee26092838cd064ff87e8ee1e9cedc24c775c"
    ],
    "tests/val_001_06a_ui/d12_duplicate_before_orphan.rs": [
        274,
        "65e6e964b86b755b75f0adb835f199718197293e7e1ed12353f41288f370582c"
    ],
    "tests/val_001_06a_ui/d12_orphan_operator_order.rs": [
        258,
        "ae90be09583df121ad67316ed4861f8473a1b9d194f97906b914046d1e48d5cc"
    ],
    "tests/val_001_06a_ui/d12_lhs_before_self.rs": [
        230,
        "07cc9c476fe8b9ba9dc4ca5246e372cb648453066554991e98efd1ba8b67007b"
    ],
    "tests/val_001_06a_ui/d12_resolution_order.rs": [
        256,
        "fa867ea7cfd2329a3d376f66d6e3d8932fda034d9eaccdae649f2e1196ac4917"
    ]
}
fixture_pins = {path: tuple(value) for path, value in fixture_pins.items()}

diagnostics = {
    "d01_bare": [
        {
            "message": "greater_than_field requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d01_non_string": [
        {
            "message": "greater_than_field requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d01_suffixed": [
        {
            "message": "greater_than_field requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d01_ambiguous": [
        {
            "message": "greater_than_field requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d02_duplicate_same": [
        {
            "message": "duplicate greater_than_field",
            "line": 7,
            "column_start": 42,
            "column_end": 60,
            "byte_start": 176,
            "byte_end": 194,
            "primary_text": "greater_than_field"
        }
    ],
    "d02_duplicate_across": [
        {
            "message": "duplicate equal_to_field",
            "line": 8,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 186,
            "byte_end": 200,
            "primary_text": "equal_to_field"
        }
    ],
    "d03_orphan": [
        {
            "message": "error_less_than_field requires less_than_field",
            "line": 7,
            "column_start": 14,
            "column_end": 35,
            "byte_start": 148,
            "byte_end": 169,
            "primary_text": "error_less_than_field"
        }
    ],
    "d03_duplicate_message": [
        {
            "message": "duplicate error_not_equal_to_field",
            "line": 7,
            "column_start": 74,
            "column_end": 98,
            "byte_start": 208,
            "byte_end": 232,
            "primary_text": "error_not_equal_to_field"
        }
    ],
    "d04_non_string": [
        {
            "message": "error_greater_than_or_equal_field requires a string literal",
            "line": 7,
            "column_start": 51,
            "column_end": 84,
            "byte_start": 185,
            "byte_end": 218,
            "primary_text": "error_greater_than_or_equal_field"
        }
    ],
    "d04_suffixed": [
        {
            "message": "error_greater_than_or_equal_field requires a string literal",
            "line": 7,
            "column_start": 51,
            "column_end": 84,
            "byte_start": 185,
            "byte_end": 218,
            "primary_text": "error_greater_than_or_equal_field"
        }
    ],
    "d04_ambiguous": [
        {
            "message": "error_greater_than_or_equal_field requires a string literal",
            "line": 7,
            "column_start": 51,
            "column_end": 84,
            "byte_start": 185,
            "byte_end": 218,
            "primary_text": "error_greater_than_or_equal_field"
        }
    ],
    "d05_raw": [
        {
            "message": "less_than_or_equal_field requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 38,
            "byte_start": 148,
            "byte_end": 172,
            "primary_text": "less_than_or_equal_field"
        }
    ],
    "d05_path": [
        {
            "message": "less_than_or_equal_field requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 38,
            "byte_start": 148,
            "byte_end": 172,
            "primary_text": "less_than_or_equal_field"
        }
    ],
    "d05_whitespace": [
        {
            "message": "less_than_or_equal_field requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 38,
            "byte_start": 148,
            "byte_end": 172,
            "primary_text": "less_than_or_equal_field"
        }
    ],
    "d05_empty": [
        {
            "message": "less_than_or_equal_field requires an unqualified Rust field name",
            "line": 7,
            "column_start": 14,
            "column_end": 38,
            "byte_start": 148,
            "byte_end": 172,
            "primary_text": "less_than_or_equal_field"
        }
    ],
    "d06_self": [
        {
            "message": "equal_to_field cannot reference its own field",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d06_unknown": [
        {
            "message": "greater_than_field references an unknown field",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d06_mapped_alias": [
        {
            "message": "greater_than_field references an unknown field",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d07_lhs_relation": [
        {
            "message": "equal_to_field is not supported on relation fields",
            "line": 8,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 201,
            "byte_end": 215,
            "primary_text": "equal_to_field"
        }
    ],
    "d07_rhs_relation": [
        {
            "message": "equal_to_field cannot reference a relation field",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d08_alias": [
        {
            "message": "equal_to_field requires supported field types",
            "line": 8,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 166,
            "byte_end": 180,
            "primary_text": "equal_to_field"
        }
    ],
    "d08_qualified": [
        {
            "message": "equal_to_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d08_unsupported": [
        {
            "message": "equal_to_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d08_ordered_string": [
        {
            "message": "greater_than_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d08_ordered_bool": [
        {
            "message": "greater_than_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d09_alias": [
        {
            "message": "equal_to_field requires supported field types",
            "line": 8,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 166,
            "byte_end": 180,
            "primary_text": "equal_to_field"
        }
    ],
    "d09_qualified": [
        {
            "message": "equal_to_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d09_unsupported": [
        {
            "message": "equal_to_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d09_ordered_string": [
        {
            "message": "greater_than_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d09_ordered_bool": [
        {
            "message": "greater_than_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d10_i32_i64": [
        {
            "message": "greater_than_field requires matching inner field types",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d10_string_bool": [
        {
            "message": "equal_to_field requires matching inner field types",
            "line": 7,
            "column_start": 14,
            "column_end": 28,
            "byte_start": 148,
            "byte_end": 162,
            "primary_text": "equal_to_field"
        }
    ],
    "d11_prior_custom": [
        {
            "message": "custom requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "custom"
        }
    ],
    "d11_shape_before_duplicate": [
        {
            "message": "equal_to_field requires a string literal",
            "line": 7,
            "column_start": 70,
            "column_end": 84,
            "byte_start": 204,
            "byte_end": 218,
            "primary_text": "equal_to_field"
        }
    ],
    "d11_rule_before_message_shape": [
        {
            "message": "not_equal_to_field requires a string literal",
            "line": 7,
            "column_start": 47,
            "column_end": 65,
            "byte_start": 181,
            "byte_end": 199,
            "primary_text": "not_equal_to_field"
        }
    ],
    "d11_operator_shape_order": [
        {
            "message": "greater_than_field requires a string literal",
            "line": 7,
            "column_start": 41,
            "column_end": 59,
            "byte_start": 175,
            "byte_end": 193,
            "primary_text": "greater_than_field"
        }
    ],
    "d12_duplicate_before_orphan": [
        {
            "message": "duplicate equal_to_field",
            "line": 7,
            "column_start": 70,
            "column_end": 84,
            "byte_start": 204,
            "byte_end": 218,
            "primary_text": "equal_to_field"
        }
    ],
    "d12_orphan_operator_order": [
        {
            "message": "error_greater_than_field requires greater_than_field",
            "line": 7,
            "column_start": 46,
            "column_end": 70,
            "byte_start": 180,
            "byte_end": 204,
            "primary_text": "error_greater_than_field"
        }
    ],
    "d12_lhs_before_self": [
        {
            "message": "greater_than_field requires supported field types",
            "line": 7,
            "column_start": 14,
            "column_end": 32,
            "byte_start": 148,
            "byte_end": 166,
            "primary_text": "greater_than_field"
        }
    ],
    "d12_resolution_order": [
        {
            "message": "greater_than_field references an unknown field",
            "line": 7,
            "column_start": 44,
            "column_end": 62,
            "byte_start": 178,
            "byte_end": 196,
            "primary_text": "greater_than_field"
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
    name = "val_001_06a_ui_" + case
    src = root / "tests" / "val_001_06a_ui" / (case + ".rs")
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
        e = P(tempfile.mkdtemp(prefix="rquery-field-comparison-diagnostics-")).resolve()
    else:
        e = args.evidence_dir.absolute()
        need(e.resolve() == e and root not in e.parents and e != root, "evidence outside repository")
        e.mkdir(mode=0o700)
    print("field comparison diagnostics evidence:", e, flush=True)
    states = dict.fromkeys(diagnostics, "NotRun")
    status = "STOP"
    reason = "incomplete"
    try:
        need(len(diagnostics) == len(fixture_pins) == 40
             and sum(map(len, diagnostics.values())) == 40
             and set(fixture_pins) == {"tests/val_001_06a_ui/" + k + ".rs" for k in diagnostics},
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
        reason = "40 fixtures, 40 exact errors"
    except BaseException as ex:
        reason = type(ex).__name__ + ": " + str(ex)
    finally:
        rec("result.json", dict(status=status, reason=reason, states=states))
    if status != "MATCH":
        print("VAL-001-06a diagnostics STOP: " + reason, file=sys.stderr, flush=True)
        return 1
    print("VAL-001-06a diagnostics: 40/40 PASS, 40 errors", flush=True)
    return 0

if __name__ == "__main__":
    sys.exit(main())
