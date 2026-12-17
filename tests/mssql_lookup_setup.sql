IF OBJECT_ID('LookupLegacyPairs','U') IS NOT NULL DROP TABLE LookupLegacyPairs;
IF OBJECT_ID('LookupLegacy','U') IS NOT NULL DROP TABLE LookupLegacy;
CREATE TABLE LookupLegacy (Id INT PRIMARY KEY, Label NVARCHAR(50) NOT NULL);
INSERT INTO LookupLegacy VALUES (7, 'First'), (17, 'Second');
CREATE TABLE LookupLegacyPairs (PartA INT NOT NULL, PartB INT NOT NULL, Label NVARCHAR(50) NOT NULL, PRIMARY KEY (PartA, PartB));
INSERT INTO LookupLegacyPairs VALUES (4, 1, 'North'), (4, 2, 'South');
GO
