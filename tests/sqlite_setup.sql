CREATE TABLE Countries (
    CountryId TEXT PRIMARY KEY NOT NULL,
    Name TEXT NOT NULL
);
CREATE TABLE Employees (
    EmployeeId INTEGER PRIMARY KEY,
    FirstName TEXT NOT NULL,
    CountryId TEXT NOT NULL REFERENCES Countries(CountryId),
    HireDate TEXT NOT NULL
);
INSERT INTO Countries (CountryId, Name) VALUES ('Mex','Mexico'), ('USA','United States');
INSERT INTO Employees (EmployeeId, FirstName, CountryId, HireDate) VALUES
    (1,'Luis','Mex','2023-01-01 00:00:00'),
    (2,'Ana','Mex','2024-01-01 00:00:00'),
    (3,'John','USA','2022-01-01 00:00:00');
