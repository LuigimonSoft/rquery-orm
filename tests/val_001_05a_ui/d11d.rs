use rquery_orm::Entity;
type Alias = String;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("a"))]
    status: Alias,
}
fn main() {}
