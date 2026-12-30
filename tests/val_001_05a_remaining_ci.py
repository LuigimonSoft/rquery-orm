import contextlib
import hashlib
import importlib.util
import json
import os
import pathlib
import re
import stat
import subprocess
import sys
import time
import types

P = pathlib.Path
root = P.cwd().resolve()
parent = "ff904653f780fd231f5cc148a4a3027fc568ad49"
base = "0df1379e0aa3f03ba64213cdc6894e623cd4582c"
ref = "refs/heads/tmp/val-001-05a-one-of-functional-remaining"
runner = "tests/val_001_05a_remaining_ci.py"
wf = ".github/workflows/ci.yml"
target = P(os.environ["RUNNER_TEMP"]) / "oneof-remaining-target"
e = P(os.environ["RUNNER_TEMP"]) / "oneof-remaining-evidence"
e.mkdir(mode=0o700)
started = time.monotonic()
deadline = started + 4200
status = "STOP"
reason = "incomplete"
settled = False
launch_count = 0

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

def git(*args):
    return subprocess.check_output(["git", *args], cwd=root, timeout=20)

def pairs(items):
    result = {}
    for key, value in items:
        need(key not in result, "duplicate JSON key")
        result[key] = value
    return result

def strict(b):
    return json.loads(b, object_pairs_hook=pairs,
                      parse_constant=lambda x: (_ for _ in ()).throw(ValueError(x)))

pins = {
    "Cargo.lock": (59340, "61c1daedd8c4c1f170b2bbfeed52cf3a3d67479595852959b040fc89ada58b9d"),
    "Cargo.toml": (1350, "a113b5cd5780a4eb596e0c387759df1e57a99e09fad479229faad19486317419"),
    "rquery-orm-macros/Cargo.toml": (546, "1e5547e77ae6ec5767104819f01041a1b04e9bd6b2b860b44adb7b2096ebde1a"),
    "rquery-orm-macros/src/lib.rs": (63640, "470cd69283e7ef0e206f464f32daf2bed166eb02e8aa23750361a9e2b2318b1a"),
    "tests/unit_validation.rs": (1366, "5d750babd2ae5028a2a9356c9ad6b473dec8b6add74ca127a6a4f9919a09c2b9"),
    "tests/val_001_02a_characterization.rs": (13659, "15b92e4aa1b1c63b240b7d07d6138a949df94c6f51379208077552e2f2a8d9bc"),
    "tests/val_001_02a_diagnostics.py": (7142, "31b9687b0f495c1ebc7a4cceab5c968b50fad079287afad050182b3854105ac1"),
    "tests/val_001_02a_positive.rs": (9282, "8dd1b0b879b47bf7e397c9b5bc8653a5ef7c225ce7e65f415032326a8e1158fc"),
    "tests/val_001_02a_red.rs": (449, "8bdb242abb260f85dd49ff7da1f8fa722ab384babca1d9203375c821cf426c15"),
    "tests/val_001_03a_characterization.rs": (964, "f0d7481eb16e5e69a081f88ceb22b45ced867986eb2e1e46f96fe1d5f5cb66be"),
    "tests/val_001_03a_diagnostics.py": (8756, "167c49f7e89f54fb460239ab27da660ce55b74676e2604c1d7c0f1eb8ac9c2e7"),
    "tests/val_001_03a_positive.rs": (5793, "6e395cab1445aaf4a607f5df3b85cdcffec112bb3c9e69352fab74a9a3cabd99"),
    "tests/val_001_03a_red.rs": (453, "fda4b4c15959eeec2dd7c1bb59a07b6be3e9aee760cb6e898450357e49e7fbc5"),
    "tests/val_001_05a_behavior.rs": (26483, "c1f0cf5f2e0d3bd6f6788a3add321c92809f352ab012199185deb2e4138fccde"),
    "tests/val_001_05a_red.rs": (545, "a06e4345a2c247d6ca8f11500f56b97219c8b6adf884f10c27f952a0a09c5e71"),
    "tests/val_001_05a_ui/d01a.rs": (192, "28981c09b1dbe48e22a6c659984208419531609fa88843c8e5b1f308663dd51a"),
    "tests/val_001_05a_ui/d01b.rs": (198, "2ffe098de47655bf5d88d6b37b203dc32b1bb7a7897753cd6e7b5c3e56ff9075"),
    "tests/val_001_05a_ui/d02a.rs": (195, "625617d6cba5e1a33693bb4ff9fd38c2f57e20dc00c0fc006afb6077a9fe5c47"),
    "tests/val_001_05a_ui/d02b.rs": (198, "aa5237724ee38e8fc20f5fff1b12de3544f1435066ddf85f52eeafdcd844ff7b"),
    "tests/val_001_05a_ui/d02c.rs": (204, "1ee3f1590dd4d8d616594399270e257878ddd44c5d0e1efcb268e58a5455e85a"),
    "tests/val_001_05a_ui/d02d.rs": (198, "2df4af8206a405bd91c0c86bac23120556e66c9073a41a6a9eb393e78c5d32fc"),
    "tests/val_001_05a_ui/d02e.rs": (199, "8342d372845f166ade61eb5f6757070ade0f716882acf4b8b1258d8e9aec5b25"),
    "tests/val_001_05a_ui/d02f.rs": (200, "65b6a823d61c512b24c50f317107029ea87142d5d012f90c8fb40cf055baccf6"),
    "tests/val_001_05a_ui/d03.rs": (194, "175e29cf14ff01fe8ad3ca3e3bc8ec694e1db6ba5c888019e91bf6d94ce6f5d8"),
    "tests/val_001_05a_ui/d04a.rs": (647, "1d2f087d83808968fce7b1a7e569e62e0b15db4c412b091defcdde322879d511"),
    "tests/val_001_05a_ui/d04b.rs": (647, "de1eb0342bf314913d89a0357e516850b7b84358afaa3d1110bb6a4a87fefe1d"),
    "tests/val_001_05a_ui/d05a.rs": (965, "a87edf978de47365c0d936a075c2f8dfcb8d8b1730279254f3f463f3b186f7b1"),
    "tests/val_001_05a_ui/d05b.rs": (975, "8441027afb8128e1c448e8ca241300614ce2b5f4f8f920e10c0055a5fab2bc48"),
    "tests/val_001_05a_ui/d06.rs": (203, "05f49e80713b465b8c2d3231ee176e519d0495702e4aae6ddfc202d968e6cbed"),
    "tests/val_001_05a_ui/d06b.rs": (214, "ff054eef1a876080aa06ed3f0040ea1401567dbbe7f904829f58c6230ab248e5"),
    "tests/val_001_05a_ui/d06c.rs": (200, "eadaee71b78cc0152ef0d369a1a3c2dae6f8460e25daf0ce8fd2535bb066d5af"),
    "tests/val_001_05a_ui/d07a.rs": (210, "0d518de30ff48820d976fd656420bc8d90bad7503fa52b4c396ff192654b91f5"),
    "tests/val_001_05a_ui/d07b.rs": (224, "6d23b4d12ebcc59867e0f772f53cecfe9e799e70cbdece799842f0c02b7ac1f6"),
    "tests/val_001_05a_ui/d08a.rs": (211, "ac9bb8c46a7767b1c2999af0d92934db6e905d318f7e9466308efcecfc3056ea"),
    "tests/val_001_05a_ui/d08b.rs": (216, "b61612f1af75bd13d55af3204a02db083270d706e4c80824a40bdab31ed129b2"),
    "tests/val_001_05a_ui/d08c.rs": (215, "48bfb90684074850928e274670f16463f3310580fb5564db1c09ad0fae16e91e"),
    "tests/val_001_05a_ui/d08d.rs": (220, "e4d0d6fceb253a8d6940756d3a30f5441800d6397b6ebf8e750fee426b80baf4"),
    "tests/val_001_05a_ui/d09a.rs": (237, "11fcf08f2cd6a4d29665d12a27e9d6dae22d094cfede92dd9d67a8a798d68177"),
    "tests/val_001_05a_ui/d09b.rs": (251, "3063cb1e8e1c047474dec57eaa6602bc0c9aff6be9add75369c4cdd0a7bc2560"),
    "tests/val_001_05a_ui/d10.rs": (204, "ce2d130ae047b5ffe163465d470c474b1f1c12e94efcfa18b67d40a9abe41ee6"),
    "tests/val_001_05a_ui/d11a.rs": (194, "60c4d3446dfef645c37c28dfc70e7b8020766133d80ecf53d9aa15e48608b969"),
    "tests/val_001_05a_ui/d11b.rs": (202, "a3128629ef422b9b2dff1dfb87173afab76d142c319e80cf25587cfcc94b464e"),
    "tests/val_001_05a_ui/d11c.rs": (210, "44894a49066429b47414ff064393d01d3583017f7fadd5c3dd7adae16eb34fc0"),
    "tests/val_001_05a_ui/d11d.rs": (217, "659f715a7a13f7ee8e5ebf148fd473cff56fd8ff03cb75d10ea443d20bfee39b"),
    "tests/val_001_05a_ui/d11e.rs": (213, "2d96c2b8f64bc068615de3977cf6ea1c546982817587c4c8f6cf0f04245f62fd"),
    "tests/val_001_05a_ui/d11f.rs": (212, "90687413e1c96ac123a5ffc819779ef62b63c8b8cc729ddff4adaae69ec0f732"),
    "tests/val_001_05a_ui/d11g.rs": (218, "088f310038ab3411a1c5cc59b27b4fd323ed8d3a3de5567734b3a58646a167f4"),
    "tests/val_001_05a_ui/d11h.rs": (218, "c0efe7d433af5ae1f4c75f0e88ad8d6a62d5076790113ad9cf9491e431a9962b"),
    "tests/val_001_05a_ui/d11i.rs": (203, "2386c4498c97d3a95a6a74fb8d6c04c2dd9774456e6f969254387f364db2129d"),
    "tests/val_001_05a_ui/d11j.rs": (202, "12a254d72dc90c7d46876f41f6de9fc2d8230af41368dd465d7d97e669df66c5"),
    "tests/val_001_05a_ui/d11k.rs": (201, "605b3a649a2b3b5c16f503282a651e346d1bc327522086648d3d594a60fd8017"),
    "tests/val_001_05a_ui/d12a.rs": (252, "fc9d37c24effbfc114c593847457c501f3c2d719e537182dd13dcfa5cf9ddf3d"),
    "tests/val_001_05a_ui/d12b.rs": (256, "d86ffb1a3957352d41b883d329c08bd988f51017b9459a0b7cf99f41d0be974f"),
    "tests/val_001_05a_ui/d13a.rs": (233, "08103159c3d82f82c71e2a7704391a64e590752b48089191a338f0c33a3f3386"),
    "tests/val_001_05a_ui/d13b.rs": (243, "731f17b5af13c3e588a4ee7d8583876c839dc13b5133352d70b134e04f143bdd"),
    "tests/val_001_05a_ui/d13c.rs": (250, "10e0991e0ca87a9309ed961ab76f38e627d172bfa3180ca818f9ddfb6bba2bf0"),
    "tests/val_001_05a_ui/d13d.rs": (201, "76035b7ab67ce1a4d31bfcb15d96b3da7a8fe7a2338134b2b4ccf181638ad350"),
    "tests/val_001_05a_ui/d14.rs": (239, "095cec7f2f7bf9c30a17e25eb6cfb2c699cd81391cfdf2efab309a5265b47e60"),
}
tests = {
    "val_001_05a_behavior": [
        "b01",
        "b02",
        "b03",
        "b04",
        "b05",
        "b06",
        "b07",
        "b08a",
        "b08b",
        "b09a",
        "b09b",
        "b10a",
        "b10b",
        "b11",
        "b12",
        "b13a",
        "b13b",
        "b14a",
        "b14b",
        "b14c",
        "b15a",
        "b15b",
        "b16a",
        "b16b",
        "b17a",
        "b17b",
        "b18",
        "b19a",
        "b19b",
        "b19c",
        "b20a",
        "b20b",
        "b21",
        "b22a",
        "b22b",
        "b23",
        "b24",
        "b25a",
        "b25b",
        "b25c",
        "b25d",
        "b25e",
        "b25f",
        "b26",
        "b27",
        "b28"
    ],
    "unit_validation": [
        "validation_fails",
        "validation_passes"
    ],
    "val_001_02a_characterization": [
        "l01",
        "l02",
        "l03",
        "l04",
        "l05",
        "l06",
        "l07",
        "l08",
        "l09",
        "l10",
        "l11",
        "l12",
        "l13",
        "l14",
        "l15",
        "l16",
        "l17",
        "l18",
        "l19",
        "l20",
        "l21",
        "l22",
        "l23",
        "l24",
        "l25",
        "l26",
        "l27",
        "l28",
        "l29",
        "l30",
        "l31",
        "l32",
        "l33",
        "l34",
        "l35",
        "p01",
        "p02",
        "p03"
    ],
    "val_001_02a_red": [
        "r01"
    ],
    "val_001_02a_positive": [
        "p04",
        "p05",
        "p06",
        "p07",
        "p08",
        "p09",
        "p10",
        "p11",
        "p12",
        "p13",
        "p14",
        "p15",
        "p16",
        "p17",
        "p18",
        "p19",
        "p20",
        "p21",
        "p22",
        "p23",
        "p24",
        "p25",
        "p26",
        "p27"
    ],
    "val_001_03a_characterization": [
        "l01",
        "l02",
        "l03"
    ],
    "val_001_03a_red": [
        "r01"
    ],
    "val_001_03a_positive": [
        "p01",
        "p02",
        "p03",
        "p04",
        "p05",
        "p06",
        "p07",
        "p08",
        "p09",
        "p10",
        "p11",
        "p12",
        "p13",
        "p14",
        "p15",
        "p16"
    ]
}
diagnostics = {
    "d01a": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d01b": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d02a": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 22,
            "byte_start": 155,
            "byte_end": 156,
            "primary_text": "7"
        }
    ],
    "d02b": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 25,
            "byte_start": 155,
            "byte_end": 159,
            "primary_text": "b\"a\""
        }
    ],
    "d02c": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 31,
            "byte_start": 155,
            "byte_end": 165,
            "primary_text": "other(\"a\")"
        }
    ],
    "d02d": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 25,
            "byte_start": 155,
            "byte_end": 159,
            "primary_text": "true"
        }
    ],
    "d02e": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 26,
            "byte_start": 155,
            "byte_end": 160,
            "primary_text": "OTHER"
        }
    ],
    "d02f": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 27,
            "byte_start": 155,
            "byte_end": 161,
            "primary_text": "\"a\"bad"
        }
    ],
    "d03": [
        {
            "message": "one_of requires at least one member",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d04a": [
        {
            "message": "one_of supports at most 64 members",
            "line": 7,
            "column_start": 469,
            "column_end": 474,
            "byte_start": 603,
            "byte_end": 608,
            "primary_text": "\"v65\""
        }
    ],
    "d04b": [
        {
            "message": "one_of supports at most 64 members",
            "line": 7,
            "column_start": 469,
            "column_end": 474,
            "byte_start": 603,
            "byte_end": 608,
            "primary_text": "\"v64\""
        }
    ],
    "d05a": [
        {
            "message": "one_of member exceeds 256 UTF-8 bytes",
            "line": 7,
            "column_start": 21,
            "column_end": 792,
            "byte_start": 155,
            "byte_end": 926,
            "primary_text": "\"\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}x\""
        }
    ],
    "d05b": [
        {
            "message": "one_of member exceeds 256 UTF-8 bytes",
            "line": 7,
            "column_start": 31,
            "column_end": 802,
            "byte_start": 165,
            "byte_end": 936,
            "primary_text": "\"\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}\\u{e9}x\""
        }
    ],
    "d06": [
        {
            "message": "duplicate one_of member",
            "line": 7,
            "column_start": 26,
            "column_end": 30,
            "byte_start": 160,
            "byte_end": 164,
            "primary_text": "r\"a\""
        }
    ],
    "d06b": [
        {
            "message": "duplicate one_of member",
            "line": 7,
            "column_start": 31,
            "column_end": 41,
            "byte_start": 165,
            "byte_end": 175,
            "primary_text": "\"\\u{00e9}\""
        }
    ],
    "d06c": [
        {
            "message": "duplicate one_of member",
            "line": 7,
            "column_start": 25,
            "column_end": 27,
            "byte_start": 159,
            "byte_end": 161,
            "primary_text": "\"\""
        }
    ],
    "d07a": [
        {
            "message": "duplicate one_of",
            "line": 7,
            "column_start": 27,
            "column_end": 33,
            "byte_start": 161,
            "byte_end": 167,
            "primary_text": "one_of"
        }
    ],
    "d07b": [
        {
            "message": "duplicate one_of",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 175,
            "byte_end": 181,
            "primary_text": "one_of"
        }
    ],
    "d08a": [
        {
            "message": "error_one_of requires a string literal",
            "line": 7,
            "column_start": 27,
            "column_end": 39,
            "byte_start": 161,
            "byte_end": 173,
            "primary_text": "error_one_of"
        }
    ],
    "d08b": [
        {
            "message": "error_one_of requires a string literal",
            "line": 7,
            "column_start": 27,
            "column_end": 39,
            "byte_start": 161,
            "byte_end": 173,
            "primary_text": "error_one_of"
        }
    ],
    "d08c": [
        {
            "message": "error_one_of requires a string literal",
            "line": 7,
            "column_start": 27,
            "column_end": 39,
            "byte_start": 161,
            "byte_end": 173,
            "primary_text": "error_one_of"
        }
    ],
    "d08d": [
        {
            "message": "error_one_of requires a string literal",
            "line": 7,
            "column_start": 27,
            "column_end": 39,
            "byte_start": 161,
            "byte_end": 173,
            "primary_text": "error_one_of"
        }
    ],
    "d09a": [
        {
            "message": "duplicate error_one_of",
            "line": 7,
            "column_start": 47,
            "column_end": 59,
            "byte_start": 181,
            "byte_end": 193,
            "primary_text": "error_one_of"
        }
    ],
    "d09b": [
        {
            "message": "duplicate error_one_of",
            "line": 8,
            "column_start": 14,
            "column_end": 26,
            "byte_start": 195,
            "byte_end": 207,
            "primary_text": "error_one_of"
        }
    ],
    "d10": [
        {
            "message": "error_one_of requires one_of",
            "line": 7,
            "column_start": 14,
            "column_end": 26,
            "byte_start": 148,
            "byte_end": 160,
            "primary_text": "error_one_of"
        }
    ],
    "d11a": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11b": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11c": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11d": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 169,
            "byte_end": 175,
            "primary_text": "one_of"
        }
    ],
    "d11e": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11f": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11g": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11h": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11i": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11j": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 148,
            "byte_end": 154,
            "primary_text": "one_of"
        }
    ],
    "d11k": [
        {
            "message": "one_of and error_one_of require String or Option<String>",
            "line": 7,
            "column_start": 14,
            "column_end": 26,
            "byte_start": 148,
            "byte_end": 160,
            "primary_text": "error_one_of"
        }
    ],
    "d12a": [
        {
            "message": "one_of and error_one_of are not supported on relation fields",
            "line": 8,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 203,
            "byte_end": 209,
            "primary_text": "one_of"
        }
    ],
    "d12b": [
        {
            "message": "one_of and error_one_of are not supported on relation fields",
            "line": 8,
            "column_start": 14,
            "column_end": 26,
            "byte_start": 203,
            "byte_end": 215,
            "primary_text": "error_one_of"
        }
    ],
    "d13a": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 28,
            "column_end": 34,
            "byte_start": 162,
            "byte_end": 168,
            "primary_text": "one_of"
        }
    ],
    "d13b": [
        {
            "message": "error_one_of requires a string literal",
            "line": 7,
            "column_start": 40,
            "column_end": 52,
            "byte_start": 174,
            "byte_end": 186,
            "primary_text": "error_one_of"
        }
    ],
    "d13c": [
        {
            "message": "duplicate error_one_of",
            "line": 7,
            "column_start": 47,
            "column_end": 59,
            "byte_start": 181,
            "byte_end": 193,
            "primary_text": "error_one_of"
        }
    ],
    "d13d": [
        {
            "message": "one_of requires a list of string literals",
            "line": 7,
            "column_start": 21,
            "column_end": 22,
            "byte_start": 155,
            "byte_end": 156,
            "primary_text": "7"
        }
    ],
    "d14": [
        {
            "message": "error_one_of requires a string literal",
            "line": 7,
            "column_start": 14,
            "column_end": 26,
            "byte_start": 148,
            "byte_end": 160,
            "primary_text": "error_one_of"
        },
        {
            "message": "one_of requires a list of string literals",
            "line": 9,
            "column_start": 14,
            "column_end": 20,
            "byte_start": 196,
            "byte_end": 202,
            "primary_text": "one_of"
        }
    ]
}

B = "val_001_05a_behavior"
groups = [("val_001_02a", ("val_001_02a_characterization", "val_001_02a_red", "val_001_02a_positive"), 26),
          ("val_001_03a", ("val_001_03a_characterization", "val_001_03a_red", "val_001_03a_positive"), 18)]
plan = ["B/" + n for n in tests[B]] + ["D/" + n for n in diagnostics]
plan += ["legacy/unit_validation/" + n for n in tests["unit_validation"]]
for group, names, count in groups:
    plan += ["legacy/" + t + "/" + n for t in names for n in tests[t]]
    plan += ["legacy/" + group + "/C%02d" % i for i in range(1, count + 1)]
states = dict.fromkeys(plan, "NotRun")

def budget(seconds=0):
    need(time.monotonic() + seconds < deadline, "work budget exhausted")

def source(label, scratch=None, scratch_pin=None):
    budget()
    head = git("rev-parse", "HEAD").decode().strip()
    parents = git("rev-list", "--parents", "-n", "1", head).decode().split()
    changes = git("diff", "--name-status", "--no-renames", parent, head)
    clean = git("status", "--porcelain=v1", "-z", "--untracked-files=all")
    current = {p: pin(root / p) for p in (*pins, wf, runner)}
    scratch_path = str(scratch.relative_to(root)) if scratch else None
    observed_scratch = pin(scratch) if scratch else None
    rec(label + "-source.json", dict(head=head, parents=parents, diff=changes.decode(),
        status_hex=clean.hex(), pins=current, scratch=scratch_path, scratch_pin=observed_scratch))
    need(parents == [head, parent] and head == os.environ["GITHUB_SHA"], "HEAD/parent")
    need(changes == b"M\t.github/workflows/ci.yml\nA\ttests/val_001_05a_remaining_ci.py\n", "child delta")
    expected = b"" if not scratch else b"?? " + scratch_path.encode("ascii") + b"\0"
    need(clean == expected, "worktree status")
    need(all((current[p]["bytes"], current[p]["sha256"]) == v for p, v in pins.items()), "frozen pin")
    need(current[runner]["sha256"] == os.environ["ONEOF_REMAINING_RUNNER_SHA256"], "runner pin")
    if scratch:
        need(observed_scratch == scratch_pin, "scratch identity")
    return current

def invoke(label, argv, timeout):
    global settled, launch_count
    settled = False
    budget(min(timeout, 1))
    timeout = min(timeout, deadline - time.monotonic())
    need(timeout > 0, "no operation time")
    rec(label + "-argv.json", dict(argv=argv, cwd=str(root), timeout=timeout))
    rc = None
    cause = None
    p = None
    start = time.monotonic()
    launch_count += 1
    try:
        with (e / (label + ".stdout")).open("xb") as out, (e / (label + ".stderr")).open("xb") as err:
            p = subprocess.Popen(argv, cwd=root, env=env, stdin=subprocess.DEVNULL,
                                 stdout=out, stderr=err, start_new_session=True)
            try:
                rc = p.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                p.kill()
                rc = p.wait(timeout=5)
                raise
            # Ordinary Linux observation only. No kill/retry or host-wide confinement assertion.
            try:
                os.killpg(p.pid, 0)
            except ProcessLookupError:
                settled = True
            need(settled, "process group still observed after wait")
            budget()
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
    allowed = (root_uri + "#rquery-orm@0.1.0", root_uri + "#0.1.0")
    cargo_version = (e / "cargo-version.stdout").read_bytes()
    rec(label + "-package-id.json", dict(observed=package_id, allowed=allowed, root=str(root),
        pinned_name="rquery-orm", pinned_version="0.1.0",
        cargo_version_stdout_hex=cargo_version.hex(),
        cargo_version_sha256=hashlib.sha256(cargo_version).hexdigest()))
    need(type(t) is dict and t.get("name") == name and t.get("src_path") == str(src)
         and t.get("kind") == [kind] and t.get("crate_types") == ["bin"]
         and event.get("manifest_path") == str(root / "Cargo.toml")
         and root.name == "rquery-orm" and type(package_id) is str and package_id in allowed, "artifact/diagnostic attribution")
    return t

def compile_target(name):
    label = "compile-" + name
    src = root / "tests" / (name + ".rs")
    source(label + "-before")
    rc, out, err = invoke(label, ["cargo", "test", "--locked", "--test", name,
                                  "--no-run", "--message-format=json"], 600)
    source(label + "-after")
    matches = []
    for x in events_for(rc, out, True):
        if x["reason"] == "compiler-message":
            no_error(x.get("message"))
        if x["reason"] == "compiler-artifact":
            t = x.get("target")
            need(type(t) is dict, "artifact target")
            if t.get("name") == name or t.get("src_path") == str(src):
                attribution(x, name, src, "test", label + "-" + str(len(matches)))
                need(t.get("test") is True and type(x.get("profile")) is dict
                     and x["profile"].get("test") is True and x.get("fresh") is False
                     and type(x.get("executable")) is str and type(x.get("filenames")) is list
                     and all(type(f) is str for f in x["filenames"])
                     and x["filenames"].count(x["executable"]) == 1, "test artifact identity")
                matches.append(x)
    need(len(matches) == 1, "unique test executable")
    exe = P(matches[0]["executable"])
    need(exe.is_absolute() and exe.resolve() == exe and target in exe.parents
         and bool(exe.stat().st_mode & stat.S_IXUSR), "binary containment/mode")
    identity = pin(exe)
    rec(label + "-executable.json", dict(path=str(exe), pin=identity, artifact=matches[0]))
    return exe, identity

def run_positive(name, prefix):
    exe, identity = compile_target(name)
    ids = tests[name]
    for test in ids:
        key = prefix + test
        label = key.replace("/", "-")
        states[key] = "STOP_OR_INCOMPLETE"
        source(label + "-before")
        need(pin(exe) == identity, "binary before")
        rc, out, err = invoke(label, [str(exe), test, "--exact", "--test-threads=1", "--color", "never"], 30)
        source(label + "-after")
        need(pin(exe) == identity, "binary after")
        pattern = (r"\nrunning 1 test\ntest " + re.escape(test) + r" \.\.\. ok\n\n"
                   r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
                   + str(len(ids)-1) + r" filtered out; finished in [0-9]+\.[0-9]{2}s\n\n")
        need(rc == 0 and err == b"" and out.isascii() and re.fullmatch(pattern, out.decode("ascii")),
             "exact positive oracle")
        states[key] = "MATCH"
        print(key, "MATCH", flush=True)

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

def clean_scratch(label, scratch, identity):
    need(settled and pin(scratch) == identity, "cleanup unavailable or scratch changed")
    source(label + "-cleanup-before", scratch, identity)
    scratch.unlink()
    need(not scratch.exists() and not scratch.is_symlink(), "scratch remains")
    source(label + "-restored")

def run_d(case, expected):
    global settled
    key = "D/" + case
    label = "D-" + case
    states[key] = "STOP_OR_INCOMPLETE"
    source(label + "-initial")
    settled = False
    name = "val_001_05a_ui_" + case
    src = root / "tests" / "val_001_05a_ui" / (case + ".rs")
    scratch = root / "examples" / (name + ".rs")
    need(scratch.parent.is_dir() and scratch.parent.resolve() == scratch.parent, "examples directory")
    raw = src.read_bytes()
    with scratch.open("xb") as f:
        f.write(raw)
    identity = pin(scratch)
    need((identity["bytes"], identity["sha256"]) == pins[str(src.relative_to(root))], "scratch copied")
    cause = None
    cleanup = None
    try:
        source(label + "-before", scratch, identity)
        rc, out, err = invoke(label, ["cargo", "check", "--locked", "--example", name,
                                      "--message-format=json"], 120)
        source(label + "-after", scratch, identity)
        d_oracle(rc, out, name, scratch, label, expected)
    except BaseException as ex:
        cause = type(ex).__name__ + ": " + str(ex)
    finally:
        try:
            clean_scratch(label, scratch, identity)
        except BaseException as ex:
            cleanup = type(ex).__name__ + ": " + str(ex)
        rec(label + "-outcome.json", dict(cause=cause, cleanup_error=cleanup))
    need(cause is None and cleanup is None, str((cause, cleanup)))
    states[key] = "MATCH"
    print(key, "MATCH", flush=True)

def legacy_group(group, count):
    global settled
    path = root / "tests" / (group + "_diagnostics.py")
    source(group + "-load")
    spec = importlib.util.spec_from_file_location(group + "_frozen", path)
    need(spec is not None and spec.loader is not None, "legacy loader")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    need([row[0] for row in mod.CASES] == ["C%02d" % i for i in range(1, count+1)], "legacy IDs")
    # Original run_case owns recipe and oracle. Its single Cargo call is captured,
    # attributed and bounded, and its single unlink is guarded.
    group_deadline = min(deadline, time.monotonic() + 480)
    original_unlink = P.unlink
    for row in mod.CASES:
        case = row[0]
        key = "legacy/" + group + "/" + case
        label = group + "-" + case
        states[key] = "STOP_OR_INCOMPLETE"
        source(label + "-initial")
        settled = False
        name = group + "_ui_" + case.lower()
        scratch = root / "examples" / (name + ".rs")
        need(scratch.parent.is_dir() and scratch.parent.resolve() == scratch.parent
             and not scratch.exists() and not scratch.is_symlink(), "legacy scratch absent")
        identity = None
        called = False
        removed = False
        primary_cause = None
        cleanup_cause = None
        def capture(argv, *, cwd, text, capture_output, timeout, check):
            nonlocal called, identity, primary_cause
            try:
                need(not called and argv == ["cargo", "check", "--offline", "--locked", "--example", name,
                    "--message-format=json"] and cwd == root and text is True and capture_output is True
                    and check is False and type(timeout) in (int, float) and 0 < timeout <= 120, "legacy argv")
                called = True
                identity = pin(scratch)
                source(label + "-before", scratch, identity)
                rec(label + "-scratch-source.json", dict(path=str(scratch), pin=identity,
                    bytes_hex=scratch.read_bytes().hex()))
                rc, out, err = invoke(label, argv, min(timeout, group_deadline-time.monotonic()))
                source(label + "-after", scratch, identity)
                primary_errors(rc, out, name, scratch, label, 1)
                return subprocess.CompletedProcess(argv, rc, out.decode("utf-8"), err.decode("utf-8"))
            except BaseException as ex:
                primary_cause = type(ex).__name__ + ": " + str(ex)
                raise
        def owned_unlink(path, *args, **kwargs):
            nonlocal removed, cleanup_cause
            try:
                need(path == scratch and not args and not kwargs and called and not removed
                     and identity is not None and settled and pin(scratch) == identity, "legacy cleanup ownership")
                source(label + "-cleanup-before", scratch, identity)
                original_unlink(path)
                need(not scratch.exists() and not scratch.is_symlink(), "legacy scratch remains")
                source(label + "-restored")
                removed = True
            except BaseException as ex:
                cleanup_cause = type(ex).__name__ + ": " + str(ex)
                # Defer until after original run_case returns/raises, so its
                # oracle exception is not overwritten by its finally clause.
        mod.subprocess = types.SimpleNamespace(run=capture)
        outer_cause = None
        try:
            P.unlink = owned_unlink
            with (e / (label + "-oracle.stdout")).open("x", encoding="utf-8") as out, \
                 (e / (label + "-oracle.stderr")).open("x", encoding="utf-8") as err:
                with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                    mod.run_case(row, root, group_deadline)
        except BaseException as ex:
            outer_cause = type(ex).__name__ + ": " + str(ex)
        finally:
            P.unlink = original_unlink
            rec(label + "-outcome.json", dict(primary_cause=primary_cause, oracle_cause=outer_cause,
                cleanup_cause=cleanup_cause, called=called, removed=removed))
        need(primary_cause is None and outer_cause is None and cleanup_cause is None
             and called and removed, "legacy negative STOP")
        expected = case + " PASS " + ("D" if group == "val_001_02a" else "Q") + str(row[4])
        lines = (e / (label + "-oracle.stdout")).read_text(encoding="utf-8").splitlines()
        need([x for x in lines if re.fullmatch(r"C[0-9]{2} PASS [DQ][0-9]+", x)] == [expected],
             "legacy exact ID/category")
        states[key] = "MATCH"
        print(key, "MATCH", flush=True)

try:
    need(len(plan) == len(states) == 218 and len(tests[B]) == 46 and len(diagnostics) == 43
         and sum(map(len, diagnostics.values())) == 44
         and sum(len(v) for k, v in tests.items() if k != B) == 85, "frozen denominators")
    ev = strict(P(os.environ["GITHUB_EVENT_PATH"]).read_bytes())
    rec("event.json", {k: ev[k] for k in ("created", "deleted", "forced", "before", "after", "ref")})
    need(os.environ["GITHUB_REPOSITORY"] == "LuigimonSoft/rquery-orm"
        and os.environ["GITHUB_EVENT_NAME"] == "push" and os.environ["GITHUB_REF"] == ref
        and os.environ["GITHUB_RUN_ATTEMPT"] == "1" and ev["created"] is True
        and ev["deleted"] is False and ev["forced"] is False and ev["before"] == "0"*40
        and ev["after"] == os.environ["GITHUB_SHA"] and ev["ref"] == ref, "first activation identity")
    rec("run.json", {k: os.environ.get(k) for k in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT",
        "GITHUB_JOB", "GITHUB_SHA", "ImageOS", "ImageVersion", "RUNNER_OS", "RUNNER_ARCH")})
    need(os.environ["RUNNER_OS"] == "Linux" and os.environ["RUNNER_ARCH"] == "X64", "runner")
    need(git("rev-list", "--parents", "-n", "1", parent).decode().split() == [parent, base], "G/1 parent")
    need(hashlib.sha256(git("show", parent + ":" + wf)).hexdigest()
         == "d1842cdfe7f2a2eab8d42c69f82929e793542638e0a5b06f25778a7f599528c0", "G/1 workflow")
    source("initial")
    rec("plan.json", plan)
    target.mkdir(mode=0o700)
    need(not list(target.iterdir()), "fresh target")
    env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_TERM_COLOR="never",
               RUST_BACKTRACE="0", RUST_LIB_BACKTRACE="0")
    need(not any(env.get(k) for k in ("RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER",
        "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_TARGET")), "unexpected override")
    rec("toolchain.json", {k: env.get(k) for k in ("PATH", "RUSTUP_TOOLCHAIN", "CARGO_HOME",
        "RUSTC", "CARGO_TARGET_DIR", "CARGO_TERM_COLOR", "RUST_BACKTRACE", "RUST_LIB_BACKTRACE")})
    for tool in ("cargo", "rustc"):
        p = subprocess.run([tool, "-Vv"], cwd=root, env=env, capture_output=True, timeout=20)
        (e / (tool + "-version.stdout")).write_bytes(p.stdout)
        (e / (tool + "-version.stderr")).write_bytes(p.stderr)
        need(p.returncode == 0 and p.stdout and not p.stderr, "toolchain identity")
        print(tool, p.stdout.decode("utf-8"), flush=True)
    run_positive(B, "B/")
    for case, expected in diagnostics.items():
        run_d(case, expected)
    run_positive("unit_validation", "legacy/unit_validation/")
    for group, names, count in groups:
        for name in names:
            run_positive(name, "legacy/" + name + "/")
        legacy_group(group, count)
    source("final")
    need(all(x == "MATCH" for x in states.values()) and launch_count == 226, "complete exact inventory")
    status = "REMAINING_FUNCTIONAL_OBSERVED"
    reason = "218 matching observations; independent review pending"
except BaseException as ex:
    reason = type(ex).__name__ + ": " + str(ex)
finally:
    rec("result.json", dict(status=status, reason=reason, states=states,
        launches=launch_count, credit=False, terminal="COMPLETE" if status == "REMAINING_FUNCTIONAL_OBSERVED" else "STOP"))
    print(status, reason, flush=True)
sys.exit(0 if status == "REMAINING_FUNCTIONAL_OBSERVED" else 1)
