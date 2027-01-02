use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(error_required_when = "Required")]
    value: String,
    enabled: bool,
}
fn main() {}
