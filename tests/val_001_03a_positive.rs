// VAL-001-03a: signed integer positive/negative and boundary oracles.
use rquery_orm::{Entity, Validatable};

#[test]
fn p01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than = 0)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 1 };
    assert_eq!(entity.validate(), Ok(()), "P01");
}

#[test]
fn p02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_or_equal = 0)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: -1 };
    assert_eq!(entity.validate(), Err(vec!["n must be greater than or equal to 0".to_string()]), "P02");
}

#[test]
fn p03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_or_equal = 0)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 0 };
    assert_eq!(entity.validate(), Ok(()), "P03");
}

#[test]
fn p04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than = 100)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 100 };
    assert_eq!(entity.validate(), Err(vec!["n must be less than 100".to_string()]), "P04");
}

#[test]
fn p05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than = 100)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 99 };
    assert_eq!(entity.validate(), Ok(()), "P05");
}

#[test]
fn p06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than_or_equal = 100)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 100 };
    assert_eq!(entity.validate(), Ok(()), "P06");
}

#[test]
fn p07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than_or_equal = 100)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 101 };
    assert_eq!(entity.validate(), Err(vec!["n must be less than or equal to 100".to_string()]), "P07");
}

#[test]
fn p08() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than = "-10")]
        n: i32,
    }
    let entity = Fixture { id: 1, n: -10 };
    assert_eq!(entity.validate(), Err(vec!["n must be greater than -10".to_string()]), "P08");
}

#[test]
fn p09() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_or_equal = "-9223372036854775808")]
        n: i64,
    }
    let entity = Fixture { id: 1, n: i64::MIN };
    assert_eq!(entity.validate(), Ok(()), "P09");
}

#[test]
fn p10() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than_or_equal = 9223372036854775807)]
        n: i64,
    }
    let entity = Fixture { id: 1, n: i64::MAX };
    assert_eq!(entity.validate(), Ok(()), "P10");
}

#[test]
fn p11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, greater_than = 0)]
        n: Option<i32>,
    }
    let entity = Fixture { id: 1, n: None };
    assert_eq!(entity.validate(), Ok(()), "P11");
}

#[test]
fn p12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, allow_null, error_required = "REQ", less_than = 0)]
        n: Option<i64>,
    }
    let entity = Fixture { id: 1, n: None };
    assert_eq!(entity.validate(), Err(vec!["REQ".to_string()]), "P12");
}

#[test]
fn p13() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, less_than = 0, error_less_than = "negative only")]
        n: Option<i64>,
    }
    let entity = Fixture { id: 1, n: Some(0) };
    assert_eq!(entity.validate(), Err(vec!["negative only".to_string()]), "P13");
}

#[test]
fn p14() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_or_equal = 0, less_than_or_equal = 0)]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 0 };
    assert_eq!(entity.validate(), Ok(()), "P14");
}

#[test]
fn p15() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_or_equal = 0, less_than_or_equal = 100, error_less_than_or_equal = "")]
        n: i32,
    }
    let entity = Fixture { id: 1, n: 101 };
    assert_eq!(entity.validate(), Err(vec!["".to_string()]), "P15");
}

#[test]
fn p16() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "Quantity", greater_than = 0)]
        n: i32,
        #[column(name = "Discount", less_than = 100)]
        m: i64,
    }
    let entity = Fixture { id: 1, n: 0, m: 100 };
    assert_eq!(entity.validate(), Err(vec![
        "Quantity must be greater than 0".to_string(),
        "Discount must be less than 100".to_string(),
    ]), "P16");
}
