DROP TABLE IF EXISTS LookupLegacyPairs;
DROP TABLE IF EXISTS LookupLegacy;
CREATE TABLE LookupLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL);
INSERT INTO LookupLegacy VALUES (7, 'First'), (17, 'Second');
CREATE TABLE LookupLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO LookupLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South');
DROP TABLE IF EXISTS UpdateLegacy;
CREATE TABLE UpdateLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL, Quantity INT NOT NULL);
INSERT INTO UpdateLegacy VALUES (7, 'First', 3), (17, 'Second', 9);
DROP TABLE IF EXISTS DeleteLegacyPairs;
DROP TABLE IF EXISTS DeleteLegacy;
CREATE TABLE DeleteLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL);
INSERT INTO DeleteLegacy VALUES (7, 'First'), (17, 'Second'), (71, 'Third');
CREATE TABLE DeleteLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO DeleteLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South'), (5, 1, 'East');
DROP TABLE IF EXISTS EntityDeleteLegacyPairs;
DROP TABLE IF EXISTS EntityDeleteLegacy;
CREATE TABLE EntityDeleteLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL);
INSERT INTO EntityDeleteLegacy VALUES (7, 'First'), (17, 'Second'), (71, 'Third');
CREATE TABLE EntityDeleteLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO EntityDeleteLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South'), (5, 1, 'East');

DROP TABLE IF EXISTS GeneratedLegacy;
CREATE TABLE GeneratedLegacy (Id INT PRIMARY KEY, Label TEXT NOT NULL);

DROP TABLE IF EXISTS CompositeInsertLegacy;
CREATE TABLE CompositeInsertLegacy (PartA INT NOT NULL, PartB INT NOT NULL, Label TEXT NOT NULL, PRIMARY KEY (PartA,PartB));
INSERT INTO CompositeInsertLegacy VALUES (17,1,'Seed');

DROP TABLE IF EXISTS CompositeUpdateLegacy;
CREATE TABLE CompositeUpdateLegacy(PartA INT NOT NULL,PartB INT NOT NULL,Label TEXT NOT NULL,PRIMARY KEY(PartA,PartB));
INSERT INTO CompositeUpdateLegacy VALUES (7,1,'North'),(7,2,'South'),(17,2,'East');

CREATE TABLE Linq04OrderRows (Id INT NOT NULL PRIMARY KEY, Bucket INT NOT NULL, Rank INT NOT NULL);
INSERT INTO Linq04OrderRows (Id, Bucket, Rank) VALUES (40,2,7),(10,1,9),(30,1,9),(20,2,3),(50,1,4);

CREATE TABLE CountProbe (Id INT PRIMARY KEY, Bucket INT NOT NULL, Label TEXT, Flag BOOLEAN NOT NULL);
INSERT INTO CountProbe VALUES (40,2,NULL,true),(10,1,'A',true),(30,1,NULL,false),(20,2,'B',false),(50,1,'C',true);

CREATE TABLE ProjectionProbe (ProbeId INT NOT NULL PRIMARY KEY, DisplayName TEXT, OptionalName TEXT, Large BIGINT NOT NULL, Flag BOOLEAN NOT NULL, OptionalId INT, OptionalLarge BIGINT, OptionalFlag BOOLEAN);
INSERT INTO ProjectionProbe VALUES (1,'Ana','A',3000000001,TRUE,11,4000000001,FALSE),(2,'Beto',NULL,-3000000001,FALSE,NULL,NULL,NULL),(3,'Cara',NULL,5000000001,TRUE,33,6000000001,TRUE),(4,NULL,NULL,0,TRUE,NULL,NULL,NULL);
