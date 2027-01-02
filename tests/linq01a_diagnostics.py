"""LINQ01a: 3 compile-positive and 19 attributed compile-negative fixtures; historic H01/H02 excluded. Runtime/compiler results remain NotRun until CI."""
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
compiler_commit = None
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

fixture_pins = {'tests/linq01a_ui/c01_direct.rs': (902, 'cb3f711a1e5f12c3a2f1a4c11c08045ff6193307527cd2d7e481a38e96408e6f'), 'tests/linq01a_ui/c02_alias.rs': (883, 'fcbdff8a7db5617aed184d93837bdf4cff1c8e0906f26f21ff876eb12a82ff21'), 'tests/linq01a_ui/c03_cross_module.rs': (937, 'f1308f80dc17cbd465f596994cb6d2a0a32026760b41957a1c922fcb27a9da99'), 'tests/linq01a_ui/c04_missing_entity.rs': (629, '374dd33cf80d68bbbf6cdc88efbec9d9d60d5ca9265469291ed3f5ac5a6f6a35'), 'tests/linq01a_ui/c05_unknown_source.rs': (663, '87e561d78cfdc1df24570cd36cade6aeb85f9e2cc7eb5961f12145e2b0093daf'), 'tests/linq01a_ui/c06_wrong_entity.rs': (841, 'd8497db45aacb05d8d697966a396d1f8e903dc76046b20dcb7a4420e1a768ac6'), 'tests/linq01a_ui/c07_private_source.rs': (857, 'a119dba86eb0d9dea12acf93ee35e79afb87710404297a7b012f1bded5cb9a4e'), 'tests/linq01a_ui/c08_relation_field.rs': (865, '5549cb4894d25fee7ea55ff4ec84516736362c33d92fde65e42e6a7d66468531'), 'tests/linq01a_ui/c09_empty_struct.rs': (650, 'f22a97303b64f6a0d5c113cf25e4f5ef5f267ba6a609ec90b807291212cf6737'), 'tests/linq01a_ui/c10_tuple_struct.rs': (653, 'd3ab19d7cbbe5d45912da905a2ab08ccc9500c54766d150fcb25eca950fb7a05'), 'tests/linq01a_ui/c11_enum.rs': (657, '0a17b8473e307f2c71497d32d56c26ee4c868fbb1382184e8e2da1b98d6bd577'), 'tests/linq01a_ui/c12_generic_struct.rs': (660, 'ce4d64d05700f1fd04c64e31dcba9681e2ecbaa88621f9775af026cb0fc8dd24'), 'tests/linq01a_ui/c13_duplicate_source.rs': (702, 'a4a541fe515c697af4c5a91426afa8f36c2632f273aa4a380b974c17fa3b93a4'), 'tests/linq01a_ui/c14_duplicate_attribute.rs': (714, '86c19c799d5f8afa636711bde317fd010467ea23182421d35eb5a264e4a9ab9d'), 'tests/linq01a_ui/c15_wrong_type.rs': (659, '4192e88141c32feb6fe3eda4a7f029c83306fa617a8053fd32db5f381c4f80a0'), 'tests/linq01a_ui/c16_option_mismatch.rs': (668, 'c91e09c7b7fdc815c68480e9f99dc0a1bb65f7ad8f3d39776f6bf2a1d300f9b5'), 'tests/linq01a_ui/c17a_decimal.rs': (1057, 'bcca10ea8c99172de50eccf3f937f30d2bd7de185155906e60359bef2ae2ba36'), 'tests/linq01a_ui/c17b_date.rs': (825, '56bf240fba1a7de6d672adab1554dcc20744fc09184e638076505c8b1fe1281c'), 'tests/linq01a_ui/c17c_nested_option.rs': (684, '21dec5e77852e3d62fbd36f171ddf15ddccd609a58bb8ccc60a5fb8055139c29'), 'tests/linq01a_ui/c18_union.rs': (658, '39e639aac75249b9580ac342501b29b68b3862183c9d50a465ca1692a812fb39'), 'tests/linq01a_ui/c19_sql_alias_not_source.rs': (700, '30489c1408b3f42634d3af7d6f071c0860c88dcc5b571094916f2f1f2b07b3c4'), 'tests/linq01a_ui/c20_no_deref_coercion.rs': (940, '612499fc1e13cbc1079d03040743cec65ffdd2f3d0cd3234789bdd4c3f0dc20d')}

diagnostics = {'c01_direct': {'success': True}, 'c02_alias': {'success': True}, 'c03_cross_module': {'success': True}, 'c04_missing_entity': {'success': False, 'lines': [15], 'max_errors': 1, 'message_pattern': 'projection\\ requires\\ exactly\\ one\\ entity\\ attribute'}, 'c05_unknown_source': {'success': False, 'lines': [14, 16], 'max_errors': 2, 'codes': ['E0609']}, 'c06_wrong_entity': {'success': False, 'lines': [20], 'max_errors': 1, 'codes': ['E0271']}, 'c07_private_source': {'success': False, 'lines': [20, 22], 'max_errors': 2, 'codes': ['E0616']}, 'c08_relation_field': {'success': False, 'lines': [17, 19], 'max_errors': 1, 'codes': ['E0609']}, 'c09_empty_struct': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'projection\\ requires\\ a\\ nonempty\\ named\\ struct'}, 'c10_tuple_struct': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'projection\\ requires\\ a\\ nonempty\\ named\\ struct'}, 'c11_enum': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'projection\\ requires\\ a\\ nonempty\\ named\\ struct'}, 'c12_generic_struct': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'projection\\ does\\ not\\ support\\ generic\\ DTOs'}, 'c13_duplicate_source': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'duplicate\\ projection\\ source\\ field'}, 'c14_duplicate_attribute': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'duplicate\\ projection\\ source\\ attribute'}, 'c15_wrong_type': {'success': False, 'lines': [14, 16], 'max_errors': 1, 'codes': ['E0308']}, 'c16_option_mismatch': {'success': False, 'lines': [14, 16], 'max_errors': 1, 'codes': ['E0308']}, 'c17a_decimal': {'success': False, 'lines': [27], 'max_errors': 1, 'codes': ['E0277']}, 'c17b_date': {'success': False, 'lines': [17, 19], 'max_errors': 2, 'codes': ['E0277', 'E0308']}, 'c17c_nested_option': {'success': False, 'lines': [14, 16], 'max_errors': 2, 'codes': ['E0277', 'E0308']}, 'c18_union': {'success': False, 'lines': [16], 'max_errors': 1, 'message_pattern': 'projection\\ requires\\ a\\ nonempty\\ named\\ struct'}, 'c19_sql_alias_not_source': {'success': False, 'lines': [14, 16], 'max_errors': 2, 'codes': ['E0609']}, 'c20_no_deref_coercion': {'success': False, 'lines': [22, 24], 'max_errors': 1, 'codes': ['E0308']}}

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

def c15_expansion_matches(span, msg, filename, lines):
    # One observed rustc witness for C15 only. No generic macro backtrace acceptance.
    if (filename != "examples/linq01a_ui_c15_wrong_type.rs"
            or msg.get("message") != "mismatched types"
            or len(lines) < 14 or lines[13] != "#[derive(Projection)]"):
        return False

    def span_at(file, line, a, z, start, end, text, primary=False,
                label=None, expansion=None):
        return dict(file_name=file, line_start=line, line_end=line,
                    column_start=a, column_end=z, byte_start=start, byte_end=end,
                    is_primary=primary, label=label, expansion=expansion,
                    suggested_replacement=None, suggestion_applicability=None,
                    text=[] if text is None else [
                        dict(text=text, highlight_start=a, highlight_end=z)])

    core = "/rustc/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/library/core/src/ptr/mod.rs"
    start = sum(len(line)+1 for line in lines[:13]) + 9
    call = span_at(filename, 14, 10, 20, start, start+10, lines[13])
    derive = dict(macro_decl_name="#[derive(Projection)]", span=call,
                  def_site_span=span_at("rquery-orm-macros/src/lib.rs", 1877,
                                        1, 57, 90372, 90428,
                                        "pub fn projection_derive(input:TokenStream)->TokenStream {"))
    expected = span_at(core, 2760, 5, 22, 121919, 121936, None, primary=True,
                       label="expected `*const i64`, found `*const i32`",
                       expansion=dict(macro_decl_name="::core::ptr::addr_of!",
                                      span=dict(call, expansion=derive),
                                      def_site_span=span_at(core, 2759, 1, 18,
                                                            121882, 121899, None)))
    # JSON canonical comparison also distinguishes booleans from integers.
    return json.dumps(span, sort_keys=True) == json.dumps(expected, sort_keys=True)

# Only the reviewed per-case mismatch witnesses; C15 retains its historical exact gate.
PTR_CASES = {
    "linq01a_ui_c16_option_mismatch": (14, 579, "String", "Option<String>", "std::string::String", "Option<std::string::String>"),
    "linq01a_ui_c17c_nested_option": (14, 579, "Option<Option<String>>", "Option<String>", "Option<Option<std::string::String>>", "Option<std::string::String>"),
    "linq01a_ui_c20_no_deref_coercion": (22, 853, "i32", "Box<i32>", "i32", "Box<i32>"),
}

def exact_json(a, b):
    return json.dumps(a, sort_keys=True) == json.dumps(b, sort_keys=True)

def portable_pointer_matches(name, msg, filename, lines):
    line, start, expected, found, note_expected, note_found = PTR_CASES[name]
    if (filename != "examples/" + name + ".rs" or msg.get("message") != "mismatched types"
            or len(lines) < line or lines[line-1] != "#[derive(Projection)]"
            or sum(len(x)+1 for x in lines[:line-1])+9 != start
            or not isinstance(compiler_commit, str)
            or re.fullmatch("[0-9a-f]{40}", compiler_commit) is None
            or len(msg["spans"]) != 1):
        return False
    span = msg["spans"][0]
    def span_at(file, line, a, z, start, end, text, primary=False, label=None, expansion=None):
        return dict(file_name=file, line_start=line, line_end=line,
                    column_start=a, column_end=z, byte_start=start, byte_end=end,
                    is_primary=primary, label=label, expansion=expansion,
                    suggested_replacement=None, suggestion_applicability=None,
                    text=[] if text is None else [dict(text=text, highlight_start=a, highlight_end=z)])
    core = "/rustc/" + compiler_commit + "/library/core/src/ptr/mod.rs"
    cl, cb = span.get("line_start"), span.get("byte_start")
    if type(cl) is not int or type(cb) is not int or cl < 2 or cb < 37:
        return False
    known = {
        "4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25": (2760, 121919),
        "20ddd01716a87c0fcf06ae4752d85a4abc15bcdf": (2765, 121284),
    }
    if compiler_commit in known and (cl, cb) != known[compiler_commit]:
        return False
    call = span_at(filename, line, 10, 20, start, start+10, lines[line-1])
    derive = dict(macro_decl_name="#[derive(Projection)]", span=call,
                  def_site_span=span_at("rquery-orm-macros/src/lib.rs", 1877,
                                        1, 57, 90372, 90428,
                                        "pub fn projection_derive(input:TokenStream)->TokenStream {"))
    witness = span_at(core, cl, 5, 22, cb, cb+17, None, primary=True,
                      label="expected `*const " + expected + "`, found `*const " + found + "`",
                      expansion=dict(macro_decl_name="::core::ptr::addr_of!",
                          span=dict(call, expansion=derive),
                          def_site_span=span_at(core, cl-1, 1, 18, cb-37, cb-20, None)))
    note = dict(children=[], code=None, level="note",
                message="expected raw pointer `*const " + note_expected + "`\n   found raw pointer `*const " + note_found + "`",
                rendered=None, spans=[])
    return exact_json(span, witness) and exact_json(msg["children"], [note])

SCALAR_HELP = {'linq01a_ui_c17a_decimal': [{'children': [], 'code': None, 'level': 'help', 'message': 'the following other types implement trait `rquery_orm::query::ProjectionScalar`:\n  Option<bool>\n  Option<i32>\n  Option<i64>\n  Option<std::string::String>\n  bool\n  i32\n  i64\n  std::string::String', 'rendered': None, 'spans': []}], 'linq01a_ui_c17c_nested_option': [{'children': [], 'code': None, 'level': 'help', 'message': 'the following other types implement trait `rquery_orm::query::ProjectionScalar`', 'rendered': None, 'spans': [{'byte_end': 3977, 'byte_start': 3940, 'column_end': 46, 'column_start': 9, 'expansion': {'def_site_span': {'byte_end': 3509, 'byte_start': 3479, 'column_end': 31, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 80, 'line_start': 80, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 31, 'highlight_start': 1, 'text': 'macro_rules! projection_scalar {'}]}, 'macro_decl_name': 'projection_scalar!', 'span': {'byte_end': 5479, 'byte_start': 5445, 'column_end': 35, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 117, 'line_start': 117, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 35, 'highlight_start': 1, 'text': 'projection_scalar!(bool,bool,|v|v);'}]}}, 'file_name': 'src/query/projection.rs', 'is_primary': True, 'label': '`Option<bool>`', 'line_end': 89, 'line_start': 89, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 46, 'highlight_start': 9, 'text': '        impl ProjectionScalar for Option<$ty> {'}]}, {'byte_end': 3977, 'byte_start': 3940, 'column_end': 46, 'column_start': 9, 'expansion': {'def_site_span': {'byte_end': 3509, 'byte_start': 3479, 'column_end': 31, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 80, 'line_start': 80, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 31, 'highlight_start': 1, 'text': 'macro_rules! projection_scalar {'}]}, 'macro_decl_name': 'projection_scalar!', 'span': {'byte_end': 5409, 'byte_start': 5377, 'column_end': 33, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 115, 'line_start': 115, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 33, 'highlight_start': 1, 'text': 'projection_scalar!(i32,i32,|v|v);'}]}}, 'file_name': 'src/query/projection.rs', 'is_primary': True, 'label': '`Option<i32>`', 'line_end': 89, 'line_start': 89, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 46, 'highlight_start': 9, 'text': '        impl ProjectionScalar for Option<$ty> {'}]}, {'byte_end': 3977, 'byte_start': 3940, 'column_end': 46, 'column_start': 9, 'expansion': {'def_site_span': {'byte_end': 3509, 'byte_start': 3479, 'column_end': 31, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 80, 'line_start': 80, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 31, 'highlight_start': 1, 'text': 'macro_rules! projection_scalar {'}]}, 'macro_decl_name': 'projection_scalar!', 'span': {'byte_end': 5443, 'byte_start': 5411, 'column_end': 33, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 116, 'line_start': 116, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 33, 'highlight_start': 1, 'text': 'projection_scalar!(i64,i64,|v|v);'}]}}, 'file_name': 'src/query/projection.rs', 'is_primary': True, 'label': '`Option<i64>`', 'line_end': 89, 'line_start': 89, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 46, 'highlight_start': 9, 'text': '        impl ProjectionScalar for Option<$ty> {'}]}, {'byte_end': 3977, 'byte_start': 3940, 'column_end': 46, 'column_start': 9, 'expansion': {'def_site_span': {'byte_end': 3509, 'byte_start': 3479, 'column_end': 31, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 80, 'line_start': 80, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 31, 'highlight_start': 1, 'text': 'macro_rules! projection_scalar {'}]}, 'macro_decl_name': 'projection_scalar!', 'span': {'byte_end': 5533, 'byte_start': 5481, 'column_end': 53, 'column_start': 1, 'expansion': None, 'file_name': 'src/query/projection.rs', 'is_primary': False, 'label': None, 'line_end': 118, 'line_start': 118, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 53, 'highlight_start': 1, 'text': 'projection_scalar!(String,&str,|v:&str|v.to_owned());'}]}}, 'file_name': 'src/query/projection.rs', 'is_primary': True, 'label': '`Option<std::string::String>`', 'line_end': 89, 'line_start': 89, 'suggested_replacement': None, 'suggestion_applicability': None, 'text': [{'highlight_end': 46, 'highlight_start': 9, 'text': '        impl ProjectionScalar for Option<$ty> {'}]}]}]}

def scalar_matches(name, msg, filename, lines):
    decimal = name == "linq01a_ui_c17a_decimal"
    line, a, z, typ = (27, 23, 44, "rust_decimal::Decimal") if decimal else (
        16, 25, 47, "Option<Option<std::string::String>>")
    if (filename != "examples/" + name + ".rs" or len(lines) < line or
            msg.get("message") != "the trait bound `" + typ + ": rquery_orm::query::ProjectionScalar` is not satisfied"
            or len(msg["spans"]) != 1):
        return False
    text = lines[line-1]
    start = sum(len(x)+1 for x in lines[:line-1]) + a - 1
    span = dict(file_name=filename, line_start=line, line_end=line,
                column_start=a, column_end=z, byte_start=start, byte_end=start+z-a,
                is_primary=True, label="the trait `rquery_orm::query::ProjectionScalar` is not implemented for `" + typ + "`",
                expansion=None, suggested_replacement=None, suggestion_applicability=None,
                text=[dict(text=text, highlight_start=a, highlight_end=z)])
    return exact_json(msg["spans"], [span]) and exact_json(msg["children"], SCALAR_HELP[name])

def d_oracle(rc, out, name, scratch, label, expected):
    records = events_for(rc, out, expected["success"])
    actual = []
    strict_codes = []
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
        if name in PTR_CASES or name == "linq01a_ui_c17a_decimal":
            kind = code.get("code") if isinstance(code, dict) else None
            if kind == "E0308" and name in PTR_CASES:
                need(portable_pointer_matches(name, msg, filename, lines), "pointer mismatch attribution")
            elif kind == "E0277" and name in ("linq01a_ui_c17a_decimal", "linq01a_ui_c17c_nested_option"):
                need(scalar_matches(name, msg, filename, lines), "ProjectionScalar attribution")
            else:
                raise ValueError("unexpected strict diagnostic")
            strict_codes.append(kind)
            actual.append(i)
            continue
        spans = msg["spans"]
        need(all(type(s) is dict and type(s.get("is_primary")) is bool for s in spans), "span schema")
        primary = [s for s in spans if s["is_primary"]]
        need(1 <= len(primary) <= 2, "primary source count")
        for span in primary:
            if (name == "linq01a_ui_c15_wrong_type" and len(primary) == 1
                    and type(code) is dict and code.get("code") == "E0308"
                    and c15_expansion_matches(span, msg, filename, lines)):
                continue
            line = span.get("line_start")
            need(type(line) is int and line in expected["lines"], "diagnostic operation line")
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
    if name in PTR_CASES or name == "linq01a_ui_c17a_decimal":
        wanted = (["E0277"] if name == "linq01a_ui_c17a_decimal" else
                  ["E0277", "E0308"] if name == "linq01a_ui_c17c_nested_option" else ["E0308"])
        need(sorted(strict_codes) == wanted, "strict diagnostic roster")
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
    name = "linq01a_ui_" + case
    src = root / "tests" / "linq01a_ui" / (case + ".rs")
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
    global e, deadline, package_version, source_pins, compiler_commit
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", type=P)
    args = parser.parse_args()
    if args.evidence_dir is None:
        e = P(tempfile.mkdtemp(prefix="rquery-projected-dto-diagnostics-")).resolve()
    else:
        e = args.evidence_dir.absolute()
        need(e.resolve() == e and root not in e.parents and e != root, "evidence outside repository")
        e.mkdir(mode=0o700)
    print("projected DTO diagnostics evidence:", e, flush=True)
    states = dict.fromkeys(diagnostics, "NotRun")
    status = "STOP"
    reason = "incomplete"
    try:
        need(len(diagnostics) == len(fixture_pins) == 22
             and sum(x["success"] for x in diagnostics.values()) == 3
             and set(fixture_pins) == {"tests/linq01a_ui/" + k + ".rs" for k in diagnostics},
             "diagnostic denominator")
        source_pins = {p: pin(root / p) for p in ("Cargo.toml", "Cargo.lock",
                       "rquery-orm-macros/Cargo.toml", "rquery-orm-macros/src/lib.rs", "src/query.rs", "src/query/projection.rs", "src/mapping.rs", "src/lib.rs")}
        package = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))["package"]
        need(package["name"] == "rquery-orm" and type(package["version"]) is str, "root package")
        package_version = package["version"]
        rec("source-pins.json", source_pins)
        check_sources()
        p = subprocess.run(["cargo", "-Vv"], cwd=root, capture_output=True, timeout=20)
        (e / "cargo-version.stdout").write_bytes(p.stdout)
        (e / "cargo-version.stderr").write_bytes(p.stderr)
        need(p.returncode == 0 and p.stdout and not p.stderr, "Cargo version")
        p = subprocess.run(["rustc", "-vV"], cwd=root, capture_output=True, timeout=20)
        (e / "rustc-version.stdout").write_bytes(p.stdout)
        (e / "rustc-version.stderr").write_bytes(p.stderr)
        need(p.returncode == 0 and not p.stderr, "rustc version")
        commits = re.findall(rb"(?m)^commit-hash: ([0-9a-f]{40})$", p.stdout)
        need(len(commits) == 1, "rustc commit identity")
        compiler_commit = commits[0].decode("ascii")
        deadline = time.monotonic() + 600
        for case, expected in diagnostics.items():
            states[case] = "STOP_OR_INCOMPLETE"
            run_case(case, expected)
            states[case] = "MATCH"
        check_sources()
        need(all(x == "MATCH" for x in states.values()), "incomplete diagnostics")
        status = "MATCH"
        reason = "22 fixtures, 3 compile-positive, 19 attributed compile-negative"
    except BaseException as ex:
        reason = type(ex).__name__ + ": " + str(ex)
    finally:
        rec("result.json", dict(status=status, reason=reason, states=states))
    if status != "MATCH":
        print("LINQ01a diagnostics STOP: " + reason, file=sys.stderr, flush=True)
        return 1
    print("LINQ01a diagnostics: 22/22 PASS, 3 compile-positive, 19 compile-negative", flush=True)
    return 0

if __name__ == "__main__":
    sys.exit(main())
