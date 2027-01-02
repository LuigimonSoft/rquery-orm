IF OBJECT_ID('LookupLegacyPairs','U') IS NOT NULL DROP TABLE LookupLegacyPairs;
IF OBJECT_ID('LookupLegacy','U') IS NOT NULL DROP TABLE LookupLegacy;
CREATE TABLE LookupLegacy (Id INT PRIMARY KEY, Label NVARCHAR(50) NOT NULL);
INSERT INTO LookupLegacy VALUES (7, 'First'), (17, 'Second');
CREATE TABLE LookupLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label NVARCHAR(50) NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO LookupLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South');
GO
IF OBJECT_ID('DeleteLegacyPairs','U') IS NOT NULL DROP TABLE DeleteLegacyPairs;
IF OBJECT_ID('DeleteLegacy','U') IS NOT NULL DROP TABLE DeleteLegacy;
CREATE TABLE DeleteLegacy (Id INT PRIMARY KEY, Label NVARCHAR(50) NOT NULL);
INSERT INTO DeleteLegacy VALUES (7, 'First'), (17, 'Second'), (71, 'Third');
CREATE TABLE DeleteLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label NVARCHAR(50) NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO DeleteLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South'), (5, 1, 'East');
GO
IF OBJECT_ID('EntityDeleteLegacyPairs','U') IS NOT NULL DROP TABLE EntityDeleteLegacyPairs;
IF OBJECT_ID('EntityDeleteLegacy','U') IS NOT NULL DROP TABLE EntityDeleteLegacy;
CREATE TABLE EntityDeleteLegacy (Id INT PRIMARY KEY, Label NVARCHAR(50) NOT NULL);
INSERT INTO EntityDeleteLegacy VALUES (7, 'First'), (17, 'Second'), (71, 'Third');
CREATE TABLE EntityDeleteLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label NVARCHAR(50) NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO EntityDeleteLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South'), (5, 1, 'East');
GO

IF OBJECT_ID('GeneratedLegacy','U') IS NOT NULL DROP TABLE GeneratedLegacy;
CREATE TABLE GeneratedLegacy (Id INT PRIMARY KEY, Label NVARCHAR(50) NOT NULL);
GO

IF OBJECT_ID('CompositeInsertLegacy','U') IS NOT NULL DROP TABLE CompositeInsertLegacy;
CREATE TABLE CompositeInsertLegacy (PartA INT NOT NULL, PartB INT NOT NULL, Label NVARCHAR(50) NOT NULL, PRIMARY KEY (PartA,PartB));
INSERT INTO CompositeInsertLegacy VALUES (17,1,'Seed');
GO

IF OBJECT_ID('CompositeUpdateLegacy','U') IS NOT NULL DROP TABLE CompositeUpdateLegacy;
CREATE TABLE CompositeUpdateLegacy(PartA INT NOT NULL,PartB INT NOT NULL,Label NVARCHAR(50) NOT NULL,PRIMARY KEY(PartA,PartB));
INSERT INTO CompositeUpdateLegacy VALUES (7,1,'North'),(7,2,'South'),(17,2,'East');
GO

CREATE TABLE Linq04OrderRows (Id INT NOT NULL PRIMARY KEY, Bucket INT NOT NULL, Rank INT NOT NULL);
INSERT INTO Linq04OrderRows (Id, Bucket, Rank) VALUES (40,2,7),(10,1,9),(30,1,9),(20,2,3),(50,1,4);
GO

CREATE TABLE CountProbe (Id INT PRIMARY KEY, Bucket INT NOT NULL, Label NVARCHAR(50) NULL, Flag BIT NOT NULL);
INSERT INTO CountProbe VALUES (40,2,NULL,1),(10,1,'A',1),(30,1,NULL,0),(20,2,'B',0),(50,1,'C',1);
GO

CREATE TABLE ProjectionProbe (ProbeId INT NOT NULL PRIMARY KEY, DisplayName NVARCHAR(50), OptionalName NVARCHAR(50), Large BIGINT NOT NULL, Flag BIT NOT NULL, OptionalId INT, OptionalLarge BIGINT, OptionalFlag BIT);
INSERT INTO ProjectionProbe VALUES (1,'Ana','A',3000000001,1,11,4000000001,0),(2,'Beto',NULL,-3000000001,0,NULL,NULL,NULL),(3,'Cara',NULL,5000000001,1,33,6000000001,1),(4,NULL,NULL,0,1,NULL,NULL,NULL);
GO
