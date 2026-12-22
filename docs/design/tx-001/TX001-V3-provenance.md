# TX-001 V3 isolated consolidation provenance

- Exact base commit (V2 only): `97b696191a50e4636fe324589e11887824f2a5a7`.
- Experimental branch: `experiment/tx001-v3-consolidated-source`.
- Scope: isolated source-only/test-only consolidation. No functional execution authorized or claimed.
- Original input patch order (independently supplied by Luis and verified locally):
  1. `TX001-V3-partial.patch` — SHA-256 `f5295ddd03ae14317524f6f0d439173755d10766c8aa556491d75c41fa2df709`.
  2. `TX001-V3-B05-B06.patch` — SHA-256 `c9b64082b6eda5185a420d7b99c965bd2114b131f52299326581fb4ebab810cc`.
  3. `TX001-V3-B04.patch` — SHA-256 `40e2b6251583a1cc0ba306b6dd6318df8fbce0b56ed7c8ea6e340c864278926e`.
  4. `TX001-V3-local-closure.patch` — SHA-256 `242840b3e5af912cdbc4cff201b18207a4f7e5dba0f7307cc3a341fe7dcd531b`.
- Each original unified diff hunk matched its original context exactly and uniquely in the preceding state.
- Some B04 hunks carry original line offsets inconsistent with the current repository line count; local-closure also has shifted offsets. Preserve the files unchanged. GitHub Actions independently replays all four patches using git apply and compares the three resulting Rust files byte-for-byte.
- GitHub Actions generates a single cumulative diff against the V2 SHA, reports its SHA-256, and archives it for CT-G01.
- B02 observation: The candidate still references `sys.dm_exec_connections`; ordinary-role SQL Server 2022 permission remains unverified (documented VIEW SERVER PERFORMANCE STATE).
- `TLS_AND_METADATA_REVIEWED=false` is retained and enforced in CI.
- No public API, dependency, release, existing PR, or master-branch change is authorized by this evidence.
- CT-G01 must independently review the original and cumulative evidence. Compilation alone is not functional GREEN.

## Compile-only correction

- Run 51144903432 failed with E0382: Tiberius 0.12.3 ExecuteResult::total consumes self.
- Preserve original patches; replay a separate correction that computes total once and passes it to the existing test boundary and return value.
- Exact preceding candidate: 9cccef5183bc9e52b5bab06574a96b9648dd0f97. No functional execution or gate changes.
