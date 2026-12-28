// VAL-001-03a: designated RED for missing greater_than validation.
use rquery_orm::{Entity, Validatable};

#[test]
fn r01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than = 0)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 0 };
    assert_eq!(entity.validate(), Err(vec!["n must be greater than 0".to_string()]), "R01");
}
