DROP TABLE IF EXISTS LookupLegacyPairs;
DROP TABLE IF EXISTS LookupLegacy;
CREATE TABLE LookupLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL);
INSERT INTO LookupLegacy VALUES (7, 'First'), (17, 'Second');
CREATE TABLE LookupLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO LookupLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South');
DROP TABLE IF EXISTS UpdateLegacy;
CREATE TABLE UpdateLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL, Quantity INT NOT NULL);
INSERT INTO UpdateLegacy VALUES (7, 'First', 3), (17, 'Second', 9);
