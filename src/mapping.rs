use crate::query::{PlaceholderStyle, SqlParam};

pub struct ColumnMeta {
    pub name: &'static str,
    pub required: bool,
    pub allow_null: bool,
    pub max_length: Option<usize>,
    pub min_length: Option<usize>,
    pub allow_empty: bool,
    pub regex: Option<&'static str>,
    pub error_max_length: Option<&'static str>,
    pub error_min_length: Option<&'static str>,
    pub error_required: Option<&'static str>,
    pub error_allow_null: Option<&'static str>,
    pub error_allow_empty: Option<&'static str>,
    pub error_regex: Option<&'static str>,
    pub ignore: bool,
    pub ignore_in_update: bool,
    pub ignore_in_insert: bool,
    pub ignore_in_delete: bool,
}

pub struct KeyMeta {
    pub column: &'static str,
    pub is_identity: bool,
    pub ignore_in_update: bool,
    pub ignore_in_insert: bool,
}

pub struct RelationMeta {
    pub name: &'static str,
    pub foreign_key: &'static str,
    pub table: &'static str,
    pub table_number: Option<u32>,
    pub ignore_in_update: bool,
    pub ignore_in_insert: bool,
}

pub struct TableMeta {
    pub name: &'static str,
    pub schema: Option<&'static str>,
    pub columns: &'static [ColumnMeta],
    pub keys: &'static [KeyMeta],
    pub relations: &'static [RelationMeta],
}

pub trait Entity {
    fn table() -> &'static TableMeta;
}

/// Supported dictionary key kinds for SQLite named entities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DictionaryKeyKind {
    Int,
    Guid,
    String,
}

/// A decoded key from an entity, not an SQL parameter.
#[non_exhaustive]
pub enum DictionaryKey {
    Int(i32),
    Guid(uuid::Uuid),
    String(String),
}

impl DictionaryKey {
    /// Resolve the actual Rust type, including aliases, without adding bounds
    /// to entity or query types. Used by SQLite opt-in derives.
    #[doc(hidden)]
    pub fn kind_of<K: 'static>() -> Option<DictionaryKeyKind> {
        use std::any::TypeId;
        let ty = TypeId::of::<K>();
        if ty == TypeId::of::<i32>() {
            Some(DictionaryKeyKind::Int)
        } else if ty == TypeId::of::<uuid::Uuid>() {
            Some(DictionaryKeyKind::Guid)
        } else if ty == TypeId::of::<String>() {
            Some(DictionaryKeyKind::String)
        } else {
            None
        }
    }

    #[doc(hidden)]
    pub fn from_key<K: 'static>(key: &K) -> Option<Self> {
        let key = key as &dyn std::any::Any;
        if let Some(value) = key.downcast_ref::<i32>() {
            Some(Self::Int(*value))
        } else if let Some(value) = key.downcast_ref::<uuid::Uuid>() {
            Some(Self::Guid(*value))
        } else {
            key.downcast_ref::<String>().map(|value| Self::String(value.clone()))
        }
    }
}

pub trait FromRowNamed: Sized {
    fn from_row_ms(row: &tiberius::Row) -> anyhow::Result<Self>;
    fn from_row_pg(row: &tokio_postgres::Row) -> anyhow::Result<Self>;

    /// SQLite is opt-in. Existing server-only implementations need no changes.
    fn from_row_sqlite(_row: &crate::SqliteRow<'_, '_>) -> anyhow::Result<Self> {
        Err(crate::SqliteQueryError::MappingNotEnabled.into())
    }

    /// Whether this implementation provides SQLite row mapping.
    fn supports_sqlite() -> bool {
        false
    }

    /// Opt-in metadata for the dictionary terminal. Unsupported key types
    /// and existing manual implementations return None by default.
    fn sqlite_dictionary_key_kind() -> Option<DictionaryKeyKind> {
        None
    }

    /// Extract the key from the mapped entity.
    fn sqlite_dictionary_key(&self) -> Option<DictionaryKey> {
        None
    }
}

// Like FromRowNamed, but expects column names to be prefixed with
// a short identifier, e.g., "t_ColumnName" or "u_ColumnName".
pub trait FromRowWithPrefix: Sized {
    fn from_row_ms_with(row: &tiberius::Row, prefix: &str) -> anyhow::Result<Self>;
    fn from_row_pg_with(row: &tokio_postgres::Row, prefix: &str) -> anyhow::Result<Self>;

    /// Opt-in SQLite prefixed mapping; legacy implementations remain valid.
    fn from_row_sqlite_with(_row: &crate::SqliteRow<'_, '_>, _prefix: &str) -> anyhow::Result<Self> {
        Err(crate::SqliteQueryError::MappingNotEnabled.into())
    }

    fn supports_sqlite_prefix() -> bool {
        false
    }
}

pub trait Validatable {
    fn validate(&self) -> Result<(), Vec<String>>;
}

pub trait Persistable {
    /// SQLite opt-in INSERT values in declaration order. Legacy implementations
    /// need not implement this hook. Identifiers are quoted by the repository.
    /// Names must be unique (ASCII case-insensitive). For explicit INSERT,
    /// include exactly one non-NULL entry for each key part; the schema must
    /// enforce uniqueness of the complete key. For generated-key INSERT, omit the identity column entirely.
    fn sqlite_insert_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        None
    }

    /// SQLite opt-in UPDATE values: all explicit non-NULL key parts and
    /// writable non-key columns only. For UPDATE, names must be ASCII
    /// case-insensitively unique. The repository separates every key part from SET; the schema
    /// must enforce physical complete-key uniqueness. Composite SQLite entity DELETE
    /// also invokes this complete hook, which may read/convert non-key fields.
    /// DELETE ignores non-key entries (including duplicate names), accepts
    /// a key-only result, and requires exactly one non-NULL bound value per
    /// metadata key part. Manual mappings must supply the corresponding values.
    /// Single-key DELETE and legacy implementations need no hook.
    fn sqlite_update_values(&self) -> Option<Vec<(&'static str, SqlParam)>> {
        None
    }

    fn build_insert(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>, bool);
    fn build_update(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>);
    fn build_delete(&self, style: PlaceholderStyle) -> (String, Vec<SqlParam>);
    fn build_delete_by_key(key: SqlParam, style: PlaceholderStyle) -> (String, Vec<SqlParam>);
}

pub trait KeyAsInt {
    fn key(&self) -> i32;
}

pub trait KeyAsGuid {
    fn key(&self) -> uuid::Uuid;
}

pub trait KeyAsString {
    fn key(&self) -> String;
}
