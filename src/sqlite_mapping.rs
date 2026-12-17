//! Strict, typed reads of SQLite result columns.
use chrono::NaiveDateTime;
use rusqlite::{types::{Type, ValueRef}, Row};
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum SqliteMappingError {
    #[error("SQLite column {column} is missing")]
    MissingColumn { column: String },
    #[error("SQLite column {column} is NULL but {expected} is required")]
    UnexpectedNull { column: String, expected: &'static str },
    #[error("SQLite column {column} has storage class {actual:?}; expected {expected}")]
    TypeMismatch { column: String, expected: &'static str, actual: Type },
    #[error("SQLite column {column} contains an invalid {expected}")]
    InvalidValue { column: String, expected: &'static str },
    #[error("SQLite optional entity {table} has no key metadata")]
    MissingEntityKey { table: &'static str },
    #[error("SQLite optional entity {table} has a partially NULL key")]
    PartialEntityKey { table: &'static str },
    #[error("SQLite column {column} could not be read")]
    ReadFailure { column: String },
}

/// A borrowed SQLite result row. Reads do not perform storage-class coercion.
pub struct SqliteRow<'row, 'stmt> {
    source: RowSource<'row, 'stmt>,
}

enum RowSource<'row, 'stmt> {
    Native(&'row Row<'stmt>),
    Owned(&'row OwnedSqliteRow),
}

// Preserve storage classes, including invalid UTF-8 TEXT, across the worker
// boundary. rusqlite's owned Value::Text requires valid UTF-8.
pub(crate) enum OwnedSqliteValue {
    Null,
    Integer(i64),
    Real(f64),
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

impl From<ValueRef<'_>> for OwnedSqliteValue {
    fn from(value: ValueRef<'_>) -> Self {
        match value {
            ValueRef::Null => Self::Null,
            ValueRef::Integer(value) => Self::Integer(value),
            ValueRef::Real(value) => Self::Real(value),
            ValueRef::Text(value) => Self::Text(value.to_vec()),
            ValueRef::Blob(value) => Self::Blob(value.to_vec()),
        }
    }
}

impl OwnedSqliteValue {
    fn as_ref(&self) -> ValueRef<'_> {
        match self {
            Self::Null => ValueRef::Null,
            Self::Integer(value) => ValueRef::Integer(*value),
            Self::Real(value) => ValueRef::Real(*value),
            Self::Text(value) => ValueRef::Text(value),
            Self::Blob(value) => ValueRef::Blob(value),
        }
    }
}

pub(crate) struct OwnedSqliteRow {
    pub(crate) columns: std::sync::Arc<Vec<String>>,
    pub(crate) values: Vec<OwnedSqliteValue>,
}

impl<'row, 'stmt> SqliteRow<'row, 'stmt> {
    pub fn new(row: &'row Row<'stmt>) -> Self {
        Self { source: RowSource::Native(row) }
    }

    pub(crate) fn from_owned(row: &'row OwnedSqliteRow) -> Self {
        Self { source: RowSource::Owned(row) }
    }

    pub fn get<T: FromSqliteValue>(&self, column: &str) -> Result<T, SqliteMappingError> {
        T::from_sqlite_value(self.value(column)?, column)
    }

    fn value(&self, column: &str) -> Result<ValueRef<'_>, SqliteMappingError> {
        match &self.source {
            RowSource::Native(row) => row.get_ref(column).map_err(|error| match error {
                rusqlite::Error::InvalidColumnName(_) => SqliteMappingError::MissingColumn {
                    column: column.to_owned(),
                },
                _ => SqliteMappingError::ReadFailure { column: column.to_owned() },
            }),
            RowSource::Owned(row) => {
                // Match rusqlite's ASCII case-insensitive, first-column lookup.
                let index = row.columns.iter()
                    .position(|name| name.eq_ignore_ascii_case(column))
                    .ok_or_else(|| SqliteMappingError::MissingColumn { column: column.to_owned() })?;
                row.values.get(index).map(OwnedSqliteValue::as_ref)
                    .ok_or_else(|| SqliteMappingError::ReadFailure { column: column.to_owned() })
            }
        }
    }

    // Presence is established by the join marker, not inferred from keys.
    pub(crate) fn validate_present_key(&self, table: &crate::TableMeta, prefix: &str) -> Result<(), SqliteMappingError> {
        let mut null_columns = Vec::new();
        for key in table.keys {
            let column = format!("{prefix}_{}", key.column);
            if matches!(self.value(&column)?, ValueRef::Null) {
                null_columns.push(column);
            }
        }
        if null_columns.is_empty() {
            return Ok(());
        }
        if null_columns.len() != table.keys.len() {
            return Err(SqliteMappingError::PartialEntityKey { table: table.name });
        }
        Err(SqliteMappingError::UnexpectedNull {
            column: null_columns.remove(0), expected: "entity key",
        })
    }

    /// Concatenate the prefix and column exactly; e.g. "t_" and "Id".
    pub fn get_prefixed<T: FromSqliteValue>(
        &self, prefix: &str, column: &str,
    ) -> Result<T, SqliteMappingError> {
        self.get(&format!("{prefix}{column}"))
    }
}

/// Decode a SQLite storage value without implicit coercions.
pub trait FromSqliteValue: Sized {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError>;
}

fn mismatch(value: ValueRef<'_>, column: &str, expected: &'static str) -> SqliteMappingError {
    if matches!(value, ValueRef::Null) {
        SqliteMappingError::UnexpectedNull { column: column.to_owned(), expected }
    } else {
        SqliteMappingError::TypeMismatch {
            column: column.to_owned(), expected, actual: value.data_type(),
        }
    }
}

fn invalid(column: &str, expected: &'static str) -> SqliteMappingError {
    SqliteMappingError::InvalidValue { column: column.to_owned(), expected }
}

fn integer(value: ValueRef<'_>, column: &str, expected: &'static str) -> Result<i64, SqliteMappingError> {
    match value {
        ValueRef::Integer(number) => Ok(number),
        _ => Err(mismatch(value, column, expected)),
    }
}

fn text<'a>(value: ValueRef<'a>, column: &str, expected: &'static str) -> Result<&'a str, SqliteMappingError> {
    match value {
        ValueRef::Text(bytes) => std::str::from_utf8(bytes).map_err(|_| invalid(column, expected)),
        _ => Err(mismatch(value, column, expected)),
    }
}

impl FromSqliteValue for i32 {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        i32::try_from(integer(value, column, "i32")?).map_err(|_| invalid(column, "i32"))
    }
}

impl FromSqliteValue for i64 {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        integer(value, column, "i64")
    }
}

impl FromSqliteValue for bool {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        match integer(value, column, "bool")? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(invalid(column, "bool")),
        }
    }
}

impl FromSqliteValue for String {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        Ok(text(value, column, "String")?.to_owned())
    }
}

impl FromSqliteValue for Uuid {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        Uuid::parse_str(text(value, column, "UUID")?).map_err(|_| invalid(column, "UUID"))
    }
}

impl FromSqliteValue for Decimal {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        Decimal::from_str_exact(text(value, column, "Decimal")?).map_err(|_| invalid(column, "Decimal"))
    }
}

impl FromSqliteValue for NaiveDateTime {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        let value = text(value, column, "NaiveDateTime")?;
        NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")
            .or_else(|_| NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M:%S%.f"))
            .map_err(|_| invalid(column, "NaiveDateTime"))
    }
}

impl FromSqliteValue for Vec<u8> {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        match value {
            ValueRef::Blob(bytes) => Ok(bytes.to_vec()),
            _ => Err(mismatch(value, column, "Vec<u8>")),
        }
    }
}

impl<T: FromSqliteValue> FromSqliteValue for Option<T> {
    fn from_sqlite_value(value: ValueRef<'_>, column: &str) -> Result<Self, SqliteMappingError> {
        match value {
            ValueRef::Null => Ok(None),
            _ => T::from_sqlite_value(value, column).map(Some),
        }
    }
}


/// Entity-level SQLite mapping, independent of the legacy server row traits.
pub trait FromSqliteRow: crate::mapping::Entity + Sized {
    fn from_sqlite_row(row: &SqliteRow<'_, '_>) -> Result<Self, SqliteMappingError>;

    /// A prefix such as "t" addresses columns named "t_Id", "t_Name", etc.
    fn from_sqlite_row_with_prefix(
        row: &SqliteRow<'_, '_>, prefix: &str,
    ) -> Result<Self, SqliteMappingError>;

    /// An outer-joined entity is absent only when every key column is NULL.
    /// Missing key columns, a partially NULL composite key and malformed
    /// fields of present entities are errors, not absent entities.
    fn from_optional_sqlite_row_with_prefix(
        row: &SqliteRow<'_, '_>, prefix: &str,
    ) -> Result<Option<Self>, SqliteMappingError> {
        let table = Self::table();
        if table.keys.is_empty() {
            return Err(SqliteMappingError::MissingEntityKey { table: table.name });
        }
        let mut null_keys = 0;
        for key in table.keys {
            let column = format!("{prefix}_{}", key.column);
            if matches!(row.value(&column)?, ValueRef::Null) {
                null_keys += 1;
            }
        }
        if null_keys == table.keys.len() {
            Ok(None)
        } else if null_keys != 0 {
            Err(SqliteMappingError::PartialEntityKey { table: table.name })
        } else {
            Self::from_sqlite_row_with_prefix(row, prefix).map(Some)
        }
    }
}
