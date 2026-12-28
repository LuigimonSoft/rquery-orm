// VAL-001-03a: characterize existing signed integer validation.
use rquery_orm::{Entity, Validatable};

#[test]
fn l01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        n: i32,
    }
    let entity = Fixture { id: 1, n: i32::MIN };
    assert_eq!(entity.validate(), Ok(()), "L01");
}

#[test]
fn l02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        n: i64,
    }
    let entity = Fixture { id: 1, n: i64::MAX };
    assert_eq!(entity.validate(), Ok(()), "L02");
}

#[test]
fn l03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null)]
        n: Option<i64>,
    }
    let entity = Fixture { id: 1, n: Some(-1) };
    assert_eq!(entity.validate(), Ok(()), "L03");
}
