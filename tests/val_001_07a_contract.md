# VAL-001-07a — required_when (proposed contract / tests NotRun)

Owner ratification: 2027-01-01 18:30:42 Toronto, scope initial conditional requiredness and test-only preparation. Frozen master 76c5625f73da3c2c02c2f481a630d03b4e7a42e5. Issue [#37](https://github.com/LuigimonSoft/rquery-orm/issues/37), no implementation yet.

## Given / When / Then

- Given a direct `String` or `Option<String>` ordinary field annotated with `#[column(required_when = "enabled")]`, when the same struct's ordinary direct `bool` Rust field `enabled` is true, then a missing optional value or present empty string fails the presence check. Nothing is trimmed or mutated; whitespace alone is nonempty and is checked only via the existing optional `not_blank` rule.
- Given the condition false, then no new check is active: existing required, allow_null, allow_empty, and all other checks remain exactly as before (especially `allow_null` defaults false). Use `allow_null = true` for optional absence when condition false.
- Given unconditional required is enabled, when requiredness is violated, then its existing default/custom message wins regardless of trigger. Otherwise conditional requiredness wins over allow_null/allow_empty; one presence message only, default mapped column name plus ` is required`, optional `error_required_when` literal. Distinguish field name from mapped database column name: reference exactly a simple unqualified Rust field identifier (including valid Unicode spelling; no paths, aliases, raw identifiers, surrounding whitespace or arbitrary expressions); can refer to a later field. Read immutable same-struct bool only (no Option<bool>, relation, missing field, self reference or non-bool/qualified/alias trigger). Target is direct String or Option<String> only (no relation/qualified/alias/non-string).
- Given a present string, when any checks fail, then retain existing declaration order and per-field presence/maximum/minimum/regex/not_blank/one_of/starts_with/ends_with/contains order. No stopping subsequent present-value checks, no extra absent-value checks. No new public API, TASS, dependencies, database validation behavior or general predicate execution. Ordinary repository INSERT/UPDATE continue existing sanitized EntityValidationError::Rejected; direct validate returns original messages. Returning-id and scoped INSERT, DELETE and native errors retain their current contracts.
- Compile diagnostics: per field, rule/message require suffix-free string literal; at most one of each across all column attributes; message requires rule; simple field name syntax, recognized direct target, no relation, resolve same-struct existing non-self field, direct bool trigger. Each invalid independent fixture must eventually reject with its exact designated diagnostic, not unrelated errors. No compiler execution here.

## Behavior roster

- `b01_true_string_empty`: expected exact failure message vector, predicted historical RED; final GREEN expected PASS.
- `b02_false_string_empty`: expected success, predicted historical PASS; final GREEN expected PASS.
- `b03_true_option_none`: expected exact failure message vector, predicted historical RED; final GREEN expected PASS.
- `b04_true_option_empty`: expected exact failure message vector, predicted historical RED; final GREEN expected PASS.
- `b05_false_option_none_allowed`: expected success, predicted historical PASS; final GREEN expected PASS.
- `b06_false_option_none_forbidden`: expected exact failure message vector, predicted historical PASS; final GREEN expected PASS.
- `b07_true_whitespace_blank_only`: expected exact failure message vector, predicted historical PASS; final GREEN expected PASS.
- `b08_false_empty_forbidden`: expected exact failure message vector, predicted historical PASS; final GREEN expected PASS.
- `b09_true_valid_optional`: expected success, predicted historical PASS; final GREEN expected PASS.
- `b10_unconditional_required_wins`: expected exact failure message vector, predicted historical PASS; final GREEN expected PASS.
- `b11_forward_rust_field_reference`: expected exact failure message vector, predicted historical RED; final GREEN expected PASS.
- `b12_independent_order`: expected exact failure message vector, predicted historical RED; final GREEN expected PASS.

- `b13_true_none_overrides_null`: expected exact failure message vector, predicted historical RED; final GREEN expected PASS.
- `b14_true_empty_unconditional_wins`: expected exact failure message vector, predicted historical PASS; final GREEN expected PASS.
- `b15_false_present_runs_later_rules`: expected exact failure message vector, predicted historical PASS; final GREEN expected PASS.

The behavior file is one ordinary Cargo integration test target with 15 named tests; expected historical observation 6 causal assertion failures and 9 passing controls IF it compiles as predicted. Current macro has independent exact-name parsers; unknown keys are ignored by ordinary column match. It does not implement required_when. No claimed observed result: entry point compilation and all tests NotRun. A compile failure, wrong identity/count, unrelated failure or timeout is HOLD, not functional RED.

## Diagnostic roster

10 groups, 22 isolated ordinary Rust fixtures under val_001_07a_ui (not Cargo auto-discovered). Exact path, group, expected text and predicted dispositions in val_001_07a_matrix.json. Old macro is predicted to ignore these unknown keys where fixture legacy mapping itself compiles. A baseline compile failure must not be classified as expected new diagnostics; verify exact source and original compiler reason. New diagnostics are independently verified only after implementation; no fabricated RED or all-tests GREEN.

## Future CI route (not authorized to run)
Use existing hosted Ubuntu stable Rust/Cargo toolchain and root Cargo.lock; conventional exact named behavior target with full roster and output capture like previous VAL increments. No changes to ordinary CI or infrastructure under preparation. For intended RED, require exact 15 selectors, 9 PASS + 6 designated causal assertion failures with state/nonmutation controls and finite expected vs actual values, not merely nonzero process exit. Compile errors or unexpected counts HOLD. Diagnostic fixture compilation is separate evidence, preserve all 22 isolated diagnostic fixtures and 10 scope groups; after reviewed implementation, existing VAL diagnostics pattern can check each expected diagnostic and verified exact source/exit. Existing VAL-001-02a, -03a, -05a, -05b and unit_validation coverage stays unchanged. Future GREEN must include ordinary regression on existing Linux/macOS/Windows and server suites, and a narrow repository sanitized write-rejection/state control where integration is separately approved. No new service, install, new dependency, release, branch, actual CI or code.

## PR53 peer-review correction (NotRun)

Preserve the admitted 15 behavior and 22 isolated diagnostics unchanged. For a definitely delimited direct required_when/error_required_when assignment, malformed RHS before an ambiguous comparison/closure punctuation must reject even when recovery cannot scan later tokens. Unrelated malformed column syntax is still ignored by legacy parsing; do not enable an otherwise valid conditional item from a malformed whole attribute. Do not infer new item boundaries past ambiguous punctuation or descend into nested expressions. A valid direct Unicode Rust field name resolves normally, while raw/path/whitespace remains rejected. B16 covers true/false Unicode; B17 covers unrelated malformed, nested and discarded valid-rule compatibility with no mutation. New D01d/e/f and D10e/f/g cover definite malformed assignment and whitespace name. Prospective corrected PR gate: 17/17 behavior tests, 28/28 diagnostic fixtures in the same 10 groups. Historical 6 RED / 9 PASS remains the prior exact directed run, not a rerun or claim for the new tests. No general predicates or custom callback scope.
