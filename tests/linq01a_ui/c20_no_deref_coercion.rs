use rquery_orm::{Entity, FromRowNamed, Projection, TableMeta};
use rquery_orm::query::{OrderColumn, OrderColumns};

#[derive(Entity, Debug)]
#[table(name = "WrappedProbe")]
struct MetadataProbe { #[key(name = "Id")] id: i32 }

struct WrappedProbe { id: Box<i32> }
impl Entity for WrappedProbe {
    fn table() -> &'static TableMeta { MetadataProbe::table() }
}
impl FromRowNamed for WrappedProbe {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("compile-only fixture") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("compile-only fixture") }
}
struct WrappedColumns { id: OrderColumn<WrappedProbe> }
impl OrderColumns for WrappedProbe {
    type Columns = WrappedColumns;
    fn columns() -> Self::Columns { WrappedColumns { id: OrderColumn::__from_mapped_name("Id") } }
}

#[derive(Projection)]
#[projection(entity = WrappedProbe)]
struct View { id: i32 }
fn main() {}
