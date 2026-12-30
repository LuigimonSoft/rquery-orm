"""VAL-001-05a: 43 isolated compile-fail oracles (44 errors); no DB access."""
import argparse
import hashlib
import json
import os
from pathlib import Path as P
import stat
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
                rc = p.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                p.kill()
                rc = p.wait(timeout=5)
                raise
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
    name = "val_001_05a_ui_" + case
    src = root / "tests" / "val_001_05a_ui" / (case + ".rs")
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
        rc, out, err = invoke(label, ["cargo", "check", "--locked", "--example", name,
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
        e = P(tempfile.mkdtemp(prefix="rquery-oneof-diagnostics-")).resolve()
    else:
        e = args.evidence_dir.absolute()
        need(e.resolve() == e and root not in e.parents and e != root, "evidence outside repository")
        e.mkdir(mode=0o700)
    print("one_of diagnostics evidence:", e, flush=True)
    states = dict.fromkeys(diagnostics, "NotRun")
    status = "STOP"
    reason = "incomplete"
    try:
        need(len(diagnostics) == len(fixture_pins) == 43
             and sum(map(len, diagnostics.values())) == 44
             and set(fixture_pins) == {"tests/val_001_05a_ui/" + k + ".rs" for k in diagnostics},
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
        reason = "43 fixtures, 44 exact errors"
    except BaseException as ex:
        reason = type(ex).__name__ + ": " + str(ex)
    finally:
        rec("result.json", dict(status=status, reason=reason, states=states))
    if status != "MATCH":
        print("VAL-001-05a diagnostics STOP: " + reason, file=sys.stderr, flush=True)
        return 1
    print("VAL-001-05a diagnostics: 43/43 PASS, 44 errors", flush=True)
    return 0

if __name__ == "__main__":
    sys.exit(main())
