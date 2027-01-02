# VAL-001-06a — initial cross-property comparisons (test-only RED preparation; NotRun)

Frozen master `09b211e28580e3498a7490f8f0c389bef2663b90`. Owner ratification Jan 1 22:54:15 Toronto; #37. No implementation.

## Contract

Given an ordinary direct field with one or more of `greater_than_field`, `greater_than_or_equal_field`, `less_than_field`, `less_than_or_equal_field`, `equal_to_field`, `not_equal_to_field`, each references a different ordinary field in the same struct by its exact unqualified Rust field name. When both values are present, compare their same exact supported inner type using the corresponding Rust operator. Ordered rules support only direct i32/i64 and their direct Option forms; equality/inequality also support String/bool and direct Option forms. Direct/direct, direct/Option, Option/direct and Option/Option are allowed for equal inner type. None on either side skips comparison independently of required, required_when, allow_null and other existing presence rules (including both absent). Empty present strings participate. No casts, trimming, case-folding, Unicode normalization, mutation, or public API/DB changes. No cross-type/date/Decimal/float/relation support. Syntactic recognition rejects differently named aliases and qualified types; it cannot determine semantic shadowing of reserved-looking direct type names. Reference uses the actual Rust name, not mapped column alias; an alias that equals a real Rust field spelling resolves that real field. Forward/backward and Unicode names accepted; raw, path, whitespace, empty, self, unknown and relation references rejected.

Given multiple rules on a field, every opted-in comparison is independent, even contradictory, reciprocal or cyclic; no graph recursion or satisfiability solver. One occurrence per rule and optional error_<key> suffix-free literal across attributes. Runtime order: established legacy/presence/conditional/blank/string/numeric checks, then GT/GTE/LT/LTE/EQ/NE, then existing custom exactly once for present lhs, even when previous errors occur. Field traversal order unchanged. Default message mapped lhs followed by the corresponding phrase and exact Rust rhs field name:
- `greater_than_field`: `must be greater than field`
- `greater_than_or_equal_field`: `must be greater than or equal to field`
- `less_than_field`: `must be less than field`
- `less_than_or_equal_field`: `must be less than or equal to field`
- `equal_to_field`: `must be equal to field`
- `not_equal_to_field`: `must not be equal to field`

Optional corresponding error_<key> literal replaces default, message requires rule. No raw field values in default diagnostics. Existing Validatable string result and repository sanitization are unchanged; no new repository test or acceptance.

B12 explicitly covers a present lhs with absent optional rhs where allow_null=false: only the rhs legacy null error is emitted, no comparison error. B14 explicitly checks both numeric and string legacy errors then comparisons then custom, each callback invoked once (including empty required/nonblank lhs). These controls do not add selectors or change the causal RED denominator.

## Compile-time precedence and RED oracle

Existing parsers (including custom) first. For this increment, classify definite malformed known assignments before ambiguous punctuation, preserve unrelated malformed legacy syntax. Shape errors first (rule keys in GT/GTE/LT/LTE/EQ/NE order, then corresponding message keys in same order); duplicates by source order; orphan messages by operator order; resolve each operator in fixed order: lhs relation/type then reference syntax/self/unknown then rhs relation/type/matching inner. Exact proposed diagnostic messages and attribute-key primary spans are frozen in the matrix for independent review; compiler output is NotRun.

16 behavior groups: 14 predicted exact causal assertion mismatches and 2 baseline PASS controls; unrecognized new keys are historically ignored. 40 isolated compile-fail fixtures across D01–D12; earlier-parser control expected existing macro rejection, other baseline outcomes NotRun and not causal RED. Baseline behavior must compile and yield exactly predicted assertions before GREEN preparation. Any compile, infra, unrelated output/roster mismatch HOLD. No runtime or compiler invocation occurred.
