use rquery_orm::Entity;
#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(equal_to_field = "rhs")]
    value: std::string::String,
    rhs: std::string::String,
}
fn main() {}
