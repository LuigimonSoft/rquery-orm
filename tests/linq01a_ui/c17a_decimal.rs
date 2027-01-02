use rquery_orm::{Entity, FromRowNamed, Projection, TableMeta};
use rquery_orm::query::{OrderColumn, OrderColumns};

#[derive(Entity, Debug)]
#[table(name = "DecimalProbe", sqlite)]
struct MetadataProbe {
    #[key(name = "Id")] id: i32,
    #[column(name = "Amount")] amount: i32,
}

struct DecimalProbe { id: i32, amount: rust_decimal::Decimal }
impl Entity for DecimalProbe {
    fn table() -> &'static TableMeta { MetadataProbe::table() }
}
impl FromRowNamed for DecimalProbe {
    fn from_row_ms(_: &tiberius::Row) -> anyhow::Result<Self> { anyhow::bail!("compile-only fixture") }
    fn from_row_pg(_: &tokio_postgres::Row) -> anyhow::Result<Self> { anyhow::bail!("compile-only fixture") }
}
struct DecimalColumns { amount: OrderColumn<DecimalProbe> }
impl OrderColumns for DecimalProbe {
    type Columns = DecimalColumns;
    fn columns() -> Self::Columns { DecimalColumns { amount: OrderColumn::__from_mapped_name("Amount") } }
}

#[derive(Projection)]
#[projection(entity = DecimalProbe)]
struct View { amount: rust_decimal::Decimal }
fn main() {}
