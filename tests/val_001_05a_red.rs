use rquery_orm::{Entity, Validatable};

#[derive(Entity, Debug)]
#[table(name = "Users")]
struct Fixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(one_of("Pending", "Paid"))]
    status: String,
}

#[test]
fn r01() {
    let entity = Fixture { id: 1, status: "Other".into() };
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "R01");
}

#[test]
fn r01_control() {
    let entity = Fixture { id: 1, status: "Pending".into() };
    assert_eq!(entity.validate(), Ok(()), "R01-CONTROL");
}
