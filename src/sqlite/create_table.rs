//! Private typed CREATE TABLE renderer for the main SQLite schema.
// No production consumer is introduced by this increment.
#[derive(Clone, Copy)]
enum ColumnType {
    Integer,
    Text,
}

struct Column<'a> {
    name: &'a str,
    kind: ColumnType,
    nullable: bool,
}

struct CreateTable<'a> {
    name: &'a str,
    columns: Vec<Column<'a>>,
}

#[derive(Debug, PartialEq, Eq)]
enum RenderError {
    EmptyIdentifier,
    NulIdentifier,
    EmptyColumns,
    DuplicateColumn,
    ReservedTableName,
}

fn validate_identifier(name: &str) -> Result<(), RenderError> {
    if name.is_empty() {
        return Err(RenderError::EmptyIdentifier);
    }
    if name.contains('\0') {
        return Err(RenderError::NulIdentifier);
    }
    Ok(())
}

fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn render(table: &CreateTable<'_>) -> Result<String, RenderError> {
    validate_identifier(table.name)?;
    if table.name.as_bytes().get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"sqlite_")) {
        return Err(RenderError::ReservedTableName);
    }
    if table.columns.is_empty() {
        return Err(RenderError::EmptyColumns);
    }
    for (index, column) in table.columns.iter().enumerate() {
        validate_identifier(column.name)?;
        if table.columns[..index].iter().any(|previous| {
            previous.name.eq_ignore_ascii_case(column.name)
        }) {
            return Err(RenderError::DuplicateColumn);
        }
    }

    let columns = table.columns.iter().map(|column| {
        let kind = match column.kind {
            ColumnType::Integer => "INTEGER",
            ColumnType::Text => "TEXT",
        };
        let nullability = if column.nullable { "" } else { " NOT NULL" };
        format!("{} {}{}", quote_identifier(column.name), kind, nullability)
    }).collect::<Vec<_>>().join(", ");
    Ok(format!("CREATE TABLE main.{} ({});", quote_identifier(table.name), columns))
}

#[cfg(test)]
mod tests;
