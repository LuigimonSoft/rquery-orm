use rquery_orm::Entity;
type Score = i32;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(equal_to_field = "rhs")]
    value: Score,
    rhs: Score,
}
fn main() {}
