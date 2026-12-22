# H03 preparation annex — scaffold 1

Base: fb6aa4067026213888075db2cd81d88f8be1c88e. Preparation and compile-only authorization; runtime entry point deliberately exits before any connection. This is not the final executable preflight and cannot close F01–F04.

The standalone package retains the baseline dependency declarations and lockfile to avoid silently changing driver versions; the macro path is adjusted only for the nested package. It does not import the ORM library or transaction bridge. The compile job checks only the standalone binary, never runs it.

F01: SQL Server connection DMV remains mandatory for the current evidence route; inaccessible means BLOCKED. No alternative is accredited.
F02: strict configuration constructors are compile probes only; actual TLS source semantics, effective features and negative controls remain pending. Capture cargo tree features in compile job.
F03: entry point has no connection or transaction calls. Future runtime implementation requires independent review.
F04: fixture manifest, TLS identity association and setup-role separation remain pending.
P3: proposed deadlines 15/5/10/180 seconds; not yet enforced. Evidence schema and digest manifest remain pending.
R01 fifth patch expected digest reported by CT-G01: 73b54f43385e56e43a32025ab72ffe61faa92d3c2a665f1b904702ef574e6118 (not independently recomputed here).

No services, functional tests, gate changes or integration.
