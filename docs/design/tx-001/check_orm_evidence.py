"""Check a TX-001 candidate runner's observations; this does not run RQuery."""
import argparse
import json
from pathlib import Path
import re
import sys

ORACLE = Path(__file__).with_name("orm-oracle-0.3.json")
SEAM = {"TX-COMMIT-UNKNOWN-PROCESSED", "TX-COMMIT-UNKNOWN-NOT-PROCESSED",
        "TX-RETIRE-UNCONFIRMED"}


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate key")
        result[key] = value
    return result


def read(path):
    return json.loads(path.read_text(encoding="utf-8"), object_pairs_hook=unique_object)


def verify(report, oracle, engine, sha):
    errors = []
    if report.get("engine") != engine or report.get("sha") != sha:
        errors.append("engine or exact candidate SHA mismatch")
    for key in ("server_version", "rust_driver_version", "command_or_job"):
        if not isinstance(report.get(key), str) or not report[key].strip():
            errors.append(f"missing provenance field: {key}")
    if type(report.get("exit_code")) is not int or report["exit_code"] != 0:
        errors.append("runner did not exit successfully")
    actual = report.get("cases")
    if not isinstance(actual, dict) or actual.keys() != oracle.keys():
        return errors + ["missing or unexpected case IDs"]
    for key, expected in oracle.items():
        item = actual[key]
        if not isinstance(item, dict):
            errors.append(f"{key}: invalid case format")
            continue
        kinds = {"real-orm", "adapter-seam"} if key in SEAM else {"real-orm"}
        if item.get("evidence") not in kinds:
            errors.append(f"{key}: wrong evidence kind")
        # Canonical JSON comparison is type-strict (Python bool == 1).
        if json.dumps(item.get("observed"), sort_keys=True) != json.dumps(expected, sort_keys=True):
            errors.append(f"{key}: observations differ")
    return errors


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("report", type=Path)
    p.add_argument("--engine", required=True, choices=("postgresql", "sqlserver"))
    p.add_argument("--sha", required=True)
    args = p.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.sha):
        p.error("--sha must be the full lowercase candidate commit SHA")
    try:
        errors = verify(read(args.report), read(ORACLE), args.engine, args.sha)
    except (OSError, ValueError, AttributeError, TypeError):
        sys.exit("invalid or unreadable TX-001 evidence")
    if errors:
        sys.exit("\n".join(errors))
    print("Observations match TX-001 expectations; declared source not independently verified.")


if __name__ == "__main__":
    main()
