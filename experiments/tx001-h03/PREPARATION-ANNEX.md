# H03 preparation annex — revision 2

Status: preparation only; independent review and execution authorization pending. This revision does not close F01–F04.

## Immutable evidence

- V3 baseline: fb6aa4067026213888075db2cd81d88f8be1c88e.
- H03 scaffold: b64c754d54dd4635945a5672a086ad7070934a52; compile-only run 51185841305; feature artifact 17602155181.
- Locked source collection: 218fa21cec4da6acf091539f6f8c5428ea2c1d5e; run 51187764961, job 158098649602; artifact 17600338660; GitHub-reported ZIP SHA-256 3c749dfffb8eb978c47b0d93d0be807c7e4239419bbe6d390f4f71eb3ff53d38.
- Source collection CI verified ten package checksums against Cargo.lock. Independent semantic review must use the archived package bytes, not this summary alone.

## F01 — mandatory metadata

PostgreSQL: server version, current database, backend PID and backend start, session TLS state/version/cipher, and isolation. SQL Server: product version, DB_NAME(), session ID, login time, connection time, encrypt_option, isolation and database RCSI state. The current SQL Server route requires sys.dm_exec_connections for connection encryption evidence. Inaccessible mandatory metadata means BLOCKED. No privilege grants, bypass, or alternative route is approved. Additional metadata is exploratory and cannot substitute for mandatory evidence. RCSI off cannot pass the row-versioned route.

## F02 — TLS review targets

The locked source artifact contains tokio-postgres 0.7.13, postgres-native-tls 0.5.1, tiberius 0.12.3, native-tls 0.2.14, async-native-tls 0.4.0, tokio-native-tls 0.3.1, openssl 0.10.73, openssl-sys 0.9.109, openssl-probe 0.1.6 and postgres-protocol 0.6.8.

Review the PostgreSQL connect_tls.rs Require branch, domain forwarding in postgres-native-tls, Tiberius client/config.rs, tds/codec/pre_login.rs, client/connection.rs and client/tls_stream/opentls_tls_stream.rs, and native-tls OpenSSL backend verification defaults. These are review targets, not a substitute for independently verified source excerpts. Required encryption must not be weakened. Tiberius and PostgreSQL need not report identical errors.

Negative controls must distinguish untrusted chain, wrong server name, unavailable required TLS, acquired wrong logical database, and denied mandatory metadata. Generic connection failure is insufficient to attribute a specific rejection. Establish a positive baseline with otherwise equivalent credentials and fixture configuration. No callback or explicit transaction is permitted.

## F03 — executable boundary

The current standalone package retains the baseline lockfile and dependency declarations, with adjusted nested macro path. Its entry point exits before any connection. It is a compile-only scaffold, not the final preflight executable. Future implementation must use direct drivers only, enforce deadlines and remain execution-disabled until favorable review and specific authorization.

## F04 — fixture and identity

Before execution, bind immutable fixture image digest, expected server version, TLS destination and certificate profile, logical database and sanitized session labels in a manifest. Separate setup from ordinary dedicated and observer roles; no inherited setup privileges. Verify distinct physical sessions and lifetime identities. Do not retain setup connection merely to demonstrate separation.

## P3 — evidence and deadlines

Proposed deadlines: connect 15 s, query 5 s, close 10 s, global 180 s per engine. Not yet enforced. Record ordered check IDs, expected and observed sanitized values, disposition, source and fixture provenance, evidence references and limitations. Digest evidence files in a separate manifest without self-reference. Distinguish local release from transport close; neither proves remote retirement. Protocol digest and executable implementation remain pending.

CT-G01 reported fifth patch expected SHA-256: 73b54f43385e56e43a32025ab72ffe61faa92d3c2a665f1b904702ef574e6118; independent recomputation pending.

No services, functional tests, H04, gate changes or integration.
