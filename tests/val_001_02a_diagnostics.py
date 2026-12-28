"""VAL-001-02a: 26 isolated compile-fail oracles; no database access."""
import json
from pathlib import Path
import subprocess
import time

MESSAGES = {
    1: "not_blank requires a bare flag or boolean literal",
    2: "error_not_blank requires a string literal",
    3: "duplicate not_blank",
    4: "duplicate error_not_blank",
    5: "not_blank and error_not_blank are not supported on relation fields",
    6: "not_blank and error_not_blank require a recognized string field",
    7: "error_not_blank requires not_blank=true",
}

# ID, column items (one tuple element per attribute), type, relation, expected
# category, attribute index, and exact offending identifier occurrence.
CASES = [
    ("C01", ("not_blank = \"true\"",), "String", False, 1, 0, "not_blank", 0),
    ("C02", ("not_blank(true)",), "String", False, 1, 0, "not_blank", 0),
    ("C03", ("not_blank = 1",), "String", False, 1, 0, "not_blank", 0),
    ("C04", ("error_not_blank, not_blank",), "String", False, 2, 0, "error_not_blank", 0),
    ("C05", ("error_not_blank = 7, not_blank",), "String", False, 2, 0, "error_not_blank", 0),
    ("C06", ("error_not_blank(\"x\"), not_blank",), "String", False, 2, 0, "error_not_blank", 0),
    ("C07", ("not_blank, not_blank",), "String", False, 3, 0, "not_blank", 1),
    ("C08", ("not_blank = true", "not_blank = false",), "String", False, 3, 1, "not_blank", 0),
    ("C09", ("not_blank, error_not_blank = \"x\", error_not_blank = \"x\"",), "String", False, 4, 0, "error_not_blank", 1),
    ("C10", ("not_blank, error_not_blank = \"x\"", "error_not_blank = \"y\"",), "String", False, 4, 1, "error_not_blank", 0),
    ("C11", ("not_blank",), "String", True, 5, 0, "not_blank", 0),
    ("C12", ("not_blank = false",), "String", True, 5, 0, "not_blank", 0),
    ("C13", ("not_blank",), "i32", False, 6, 0, "not_blank", 0),
    ("C14", ("not_blank = false",), "Option<i32>", False, 6, 0, "not_blank", 0),
    ("C15", ("not_blank",), "Alias", False, 6, 0, "not_blank", 0),
    ("C16", ("not_blank",), "Option<std::string::String>", False, 6, 0, "not_blank", 0),
    ("C17", ("not_blank",), "std::string::String", False, 6, 0, "not_blank", 0),
    ("C18", ("not_blank",), "std::option::Option<String>", False, 6, 0, "not_blank", 0),
    ("C19", ("error_not_blank = \"x\"",), "String", False, 7, 0, "error_not_blank", 0),
    ("C20", ("not_blank = false, error_not_blank = \"x\"",), "String", False, 7, 0, "not_blank", 0),
    ("C21", ("error_not_blank = \"x\"",), "String", True, 5, 0, "error_not_blank", 0),
    ("C22", ("error_not_blank = \"x\"",), "i32", False, 6, 0, "error_not_blank", 0),
    ("C23", ("not_blank, not_blank = false, not_blank = \"bad\"",), "String", False, 1, 0, "not_blank", 2),
    ("C24", ("not_blank, not_blank = false, error_not_blank = 7",), "String", False, 2, 0, "error_not_blank", 0),
    ("C25", ("not_blank =",), "String", False, 1, 0, "not_blank", 0),
    ("C26", ("error_not_blank =",), "String", False, 2, 0, "error_not_blank", 0),
]


def run_case(row, root, deadline):
    case, attrs, ty, relation, category, attr_index, ident, occurrence = row
    target = "val_001_02a_ui_" + case.lower()
    path = root / "examples" / (target + ".rs")
    lines = ["use rquery_orm::Entity;"]
    if ty == "Alias":
        lines.append("type Alias = String;")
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
    import re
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
                 errors[0][1] == MESSAGES[category] and
                 len(errors[0][2]) == 1 and local(errors[0][2][0]) and
                 errors[0][2][0]["column_start"] == column and
                 errors[0][2][0]["column_end"] == column + len(ident))
        if result.returncode == 101 and exact:
            print(case + " PASS D" + str(category), flush=True)
            return
        if case in ("C25", "C26") and result.returncode == 101 and errors and all(
            own and text.startswith(("expected expression", "expected literal", "expected token"))
            and spans and all(local(span) for span in spans)
            for own, text, spans in errors
        ):
            raise SystemExit(case + " STOP: parser diagnostic at malformed attribute; candidate compiler-before-derive, not a D-oracle PASS (derive reachability unproved)")
        raise SystemExit(case + " STOP: expected unique attributable D" + str(category) +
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
    print("VAL-001-02a diagnostics: 26/26 PASS", flush=True)


if __name__ == "__main__":
    main()
