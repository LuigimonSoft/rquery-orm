-- Execute only after selecting a new, disposable RQuery test database.
-- Deliberately fails if this table already exists; no drop or overwrite.
CREATE TABLE rquery_tx_probe (
    id INTEGER NOT NULL PRIMARY KEY,
    label VARCHAR(64) NOT NULL
);
INSERT INTO rquery_tx_probe (id, label) VALUES (1, 'baseline');
