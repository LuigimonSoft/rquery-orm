"""VAL-001-03a: compile diagnostic oracles and exact CI log verification."""
import json
from pathlib import Path
import re
import subprocess
import sys
import time

# ID, column attribute items, type, relation, Q category, attr index, ident, occurrence.
CASES = [
    ("C01", ("greater_than",), "i32", False, 1, 0, "greater_than", 0),
    ("C02", ("less_than = 1.5",), "i32", False, 1, 0, "less_than", 0),
    ("C03", ("greater_than = \"-01\"",), "i32", False, 1, 0, "greater_than", 0),
    ("C04", ("less_than = 0x10",), "i32", False, 1, 0, "less_than", 0),
    ("C05", ("greater_than = -1",), "i32", False, 1, 0, "greater_than", 0),
    ("C06", ("greater_than = 0, error_greater_than = 1",), "i32", False, 2, 0, "error_greater_than", 0),
    ("C07", ("greater_than = 0", "greater_than = 1"), "i32", False, 3, 1, "greater_than", 0),
    ("C08", ("less_than = 2, error_less_than = \"a\", error_less_than = \"b\"",), "i32", False, 3, 0, "error_less_than", 1),
    ("C09", ("greater_than = 0",), "i32", True, 4, 0, "greater_than", 0),
    ("C10", ("greater_than = 0",), "String", False, 5, 0, "greater_than", 0),
    ("C11", ("less_than = 2",), "std::option::Option<i64>", False, 5, 0, "less_than", 0),
    ("C12", ("error_less_than = \"x\"",), "i32", False, 6, 0, "error_less_than", 0),
    ("C13", ("greater_than = 2147483648",), "i32", False, 7, 0, "greater_than", 0),
    ("C14", ("less_than = \"-9223372036854775809\"",), "i64", False, 7, 0, "less_than", 0),
    ("C15", ("greater_than = 0, greater_than_or_equal = 0",), "i32", False, 8, 0, "greater_than_or_equal", 0),
    ("C16", ("less_than = 5, less_than_or_equal = 5",), "i32", False, 8, 0, "less_than_or_equal", 0),
    ("C17", ("greater_than = 0, less_than = 1",), "i32", False, 9, 0, "less_than", 0),
    ("C18", ("greater_than = 9223372036854775807",), "i64", False, 9, 0, "greater_than", 0),
]


def expected(category, ident):
    if category == 1:
        return ident + " requires an unsigned decimal integer literal or canonical signed decimal string"
    if category == 2:
        return ident + " requires a string literal"
    if category == 3:
        return "duplicate " + ident
    if category == 4:
        return "numeric bounds are not supported on relation fields"
    if category == 5:
        return "numeric bounds require i32, i64, Option<i32> or Option<i64>"
    if category == 6:
        return ident + " requires " + ident.removeprefix("error_")
    if category == 7:
        return ident + " bound is outside the field type range"
    if category == 8:
        return "numeric lower bounds are mutually exclusive" if ident.startswith("greater_than") else "numeric upper bounds are mutually exclusive"
    if category == 9:
        return "numeric bounds admit no representable integer"
    raise AssertionError("unknown category")


def run_case(row, root, deadline):
    case, attrs, ty, relation, category, attr_index, ident, occurrence = row
    target = "val_001_03a_ui_" + case.lower()
    path = root / "examples" / (target + ".rs")
    lines = ["use rquery_orm::Entity;"]
    lines.extend(['#[derive(Entity, Debug)]', '#[table(name = "Users")]',
                  'struct Fixture {', '    #[key(is_identity = true)]', '    id: i32,'])
    if relation:
        lines.append('    #[relation(foreign_key = "id", table = "Related")]')
    line_no = len(lines) + attr_index + 1
    lines.extend("    #[column(" + items + ")]" for items in attrs)
    lines.extend(["    label: " + ty + ",", "}", "fn main() {}", ""])
    line = lines[line_no - 1]
    start = len("    #[column(")
    # Exact occurrence: avoid counting not_blank inside error_not_blank.
    matches = list(re.finditer(r"(?<![A-Za-z0-9_])" + ident + r"(?![A-Za-z0-9_])", line[start:]))
    column = start + matches[occurrence].start() + 1
    with path.open("x", encoding="utf-8", newline="\n") as file:
        file.write("\n".join(lines))
    try:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            raise SystemExit("STOP: diagnostic budget exhausted; " + case + " NotRun")
        result = subprocess.run(
            ["cargo", "check", "--offline", "--locked", "--example", target,
             "--message-format=json"], cwd=root, text=True, capture_output=True,
            timeout=min(120, remaining), check=False,
        )
        print(result.stderr, end="")
        errors = []
        for line in result.stdout.splitlines():
            event = json.loads(line)
            if event.get("reason") != "compiler-message":
                continue
            message = event["message"]
            if message.get("level") != "error":
                continue
            spans = [span for span in message["spans"] if span["is_primary"]]
            if not spans and re.fullmatch(r"aborting due to (\d+ previous errors?|previous error)", message["message"]):
                continue
            correct_target = (event["target"]["name"] == target and
                              Path(event["target"]["src_path"]).resolve() == path.resolve())
            errors.append((correct_target, message["message"], spans))
            print(message.get("rendered") or message["message"])
        def local(span):
            return ((root / span["file_name"]).resolve() == path.resolve()
                    and span["line_start"] == line_no)
        exact = (len(errors) == 1 and errors[0][0] and
                 errors[0][1] == expected(category, ident) and
                 len(errors[0][2]) == 1 and local(errors[0][2][0]) and
                 errors[0][2][0]["column_start"] == column and
                 errors[0][2][0]["column_end"] == column + len(ident))
        if result.returncode == 101 and exact:
            print(case + " PASS Q" + str(category), flush=True)
            return
        if case == "C05" and result.returncode == 101 and errors and all(
            own and text.startswith(("expected expression", "expected literal", "expected token"))
            and spans and all(local(span) for span in spans)
            for own, text, spans in errors
        ):
            raise SystemExit(case + " STOP: parser diagnostic at malformed attribute; candidate compiler-before-derive, not a Q-oracle PASS (derive reachability unproved)")
        raise SystemExit(case + " STOP: expected unique attributable Q" + str(category) +
                         "; cargo exit=" + str(result.returncode))
    finally:
        path.unlink()


def main():
    root = Path(__file__).resolve().parents[1]
    examples = root / "examples"
    made_dir = not examples.exists()
    if made_dir:
        examples.mkdir()
    try:
        deadline = time.monotonic() + 480
        for row in CASES:
            run_case(row, root, deadline)
    finally:
        if made_dir:
            examples.rmdir()
    print("VAL-001-03a diagnostics: 18/18 PASS", flush=True)


def verify_log(path, group):
    lines = Path(path).read_text(encoding="utf-8", errors="strict").splitlines()

    def fail(reason, relevant):
        print("STOP " + group + ": " + reason, file=sys.stderr)
        for line in relevant:
            print(repr(line), file=sys.stderr)
        raise SystemExit(1)

    if group == "diagnostics":
        actual = [line for line in lines if re.fullmatch(r"C[0-9]{2} PASS Q[0-9]+", line)]
        wanted = [case + " PASS Q" + str(category) for case, _, _, _, category, _, _, _ in CASES]
        if actual != wanted:
            fail("exact diagnostic IDs/categories differ", actual)
        summary = [line for line in lines if line.startswith("VAL-001-03a diagnostics:")]
        if summary != ["VAL-001-03a diagnostics: 18/18 PASS"]:
            fail("diagnostic summary differs", summary)
        return

    expected_ids = {
        "characterization": ["l%02d" % i for i in range(1, 4)],
        "red": ["r01"],
        "positive": ["p%02d" % i for i in range(1, 17)],
    }
    ids = expected_ids[group]
    tests = [line for line in lines if re.fullmatch(r"test \S+ \.\.\. .+", line)]
    wanted = ["test " + test_id + " ... ok" for test_id in ids]
    if sorted(tests) != sorted(wanted):
        fail("exact result IDs/status differ", tests)
    summary = [line for line in lines if line.startswith("test result:")]
    prefix = "test result: ok. %d passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;" % len(ids)
    if len(summary) != 1 or not summary[0].startswith(prefix):
        fail("test result summary differs", summary)
    print(group + ": " + str(len(ids)) + " exact PASS")


if __name__ == "__main__":
    if len(sys.argv) == 4 and sys.argv[1] == "--verify-log":
        verify_log(sys.argv[2], sys.argv[3])
    elif len(sys.argv) == 1:
        main()
    else:
        raise SystemExit("usage: script [--verify-log LOG GROUP]")
