// VAL-001-02a: static review only; all cases NotRun.
use rquery_orm::{Entity, Validatable};

#[test]
fn l01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        label: String,
    }
    let entity = Fixture { id: 1, label: "" .into() };
    assert_eq!(entity.validate(), Ok(()), "L01");
}

#[test]
fn l02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string()]), "L02");
}

#[test]
fn l03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_empty = false)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be empty".to_string()]), "L03");
}

#[test]
fn l04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, allow_empty = false)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string()]), "L04");
}

#[test]
fn l05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Ok(()), "L05");
}

#[test]
fn l06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Err(vec!["label cannot be null".to_string()]), "L06");
}

#[test]
fn l07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Ok(()), "L07");
}

#[test]
fn l08() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, allow_null)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string()]), "L08");
}

#[test]
fn l09() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        label: Option<i32>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Err(vec!["label cannot be null".to_string()]), "L09");
}

#[test]
fn l10() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required)]
        label: Option<i32>,
    }
    let entity = Fixture { id: 1, label: Some(0) };
    assert_eq!(entity.validate(), Ok(()), "L10");
}

#[test]
fn l11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required)]
        label: i32,
    }
    let entity = Fixture { id: 1, label: 0 };
    assert_eq!(entity.validate(), Ok(()), "L11");
}

#[test]
fn l12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(min_length = 2, max_length = 2)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "é".into() };
    assert_eq!(entity.validate(), Ok(()), "L12");
}

#[test]
fn l13() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(max_length = 2)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "e\u{0301}".into() };
    assert_eq!(entity.validate(), Err(vec!["label exceeds max length 2".to_string()]), "L13");
}

#[test]
fn l14() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(min_length = 2)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "a".into() };
    assert_eq!(entity.validate(), Err(vec!["label below min length 2".to_string()]), "L14");
}

#[test]
fn l15() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(min_length = 2, max_length = 2)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "ab".into() };
    assert_eq!(entity.validate(), Ok(()), "L15");
}

#[test]
fn l16() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(regex = "x")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "axz".into() };
    assert_eq!(entity.validate(), Ok(()), "L16");
}

#[test]
fn l17() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(regex = "^x$")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "axz".into() };
    assert_eq!(entity.validate(), Err(vec!["label has invalid format".to_string()]), "L17");
}

#[test]
fn l18() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, error_required = "R")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["R".to_string()]), "L18");
}

#[test]
fn l19() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(error_allow_null = "N")]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Err(vec!["N".to_string()]), "L19");
}

#[test]
fn l20() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_empty = false, error_allow_empty = "E")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["E".to_string()]), "L20");
}

#[test]
fn l21() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(max_length = 0, error_max_length = "X", min_length = 2, error_min_length = "M", regex = "^x$", error_regex = "G")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "a".into() };
    assert_eq!(entity.validate(), Err(vec!["X".to_string(), "M".to_string(), "G".to_string()]), "L21");
}

#[test]
fn l22() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, error_required = "")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["".to_string()]), "L22");
}

#[test]
fn l23() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "mapped", required)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["mapped is required".to_string()]), "L23");
}

#[test]
fn l24() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required = true, required = false)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Ok(()), "L24");
}

#[test]
fn l25() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required = "wrong literal")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Ok(()), "L25");
}

#[test]
fn l26() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(unknown_legacy_item)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Ok(()), "L26");
}

#[test]
fn l27() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_empty = false, allow_empty = true)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Ok(()), "L27");
}

#[test]
fn l28() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, min_length = 2, regex = "^x$")]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Ok(()), "L28");
}

#[test]
fn l29() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(min_length = 2, required, regex = "^x$")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string(), "label below min length 2".to_string(), "label has invalid format".to_string()]), "L29");
}

#[test]
fn l30() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required)]
        first: String,
        #[column(required)]
        second: String,
    }
    let entity = Fixture { id: 1, first: "".into(), second: "".into() };
    assert_eq!(entity.validate(), Err(vec!["first is required".to_string(), "second is required".to_string()]), "L30");
}

// Conditional: mapping/parser scaffold must compile; otherwise STOP.
#[test]
fn l31() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ignore, required)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string()]), "L31");
}

// Conditional: relation scaffold must compile; otherwise STOP.
#[test]
fn l32() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[relation(foreign_key = "id", table = "Related")]
        #[column(required)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Ok(()), "L32");
}

// Conditional: string key scaffold must compile; otherwise STOP.
#[test]
fn l33() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(not_blank)]
        label: String,
    }
    let entity = Fixture { label: " ".into() };
    assert_eq!(entity.validate(), Ok(()), "L33");
}

// Conditional: relation scaffold must compile; otherwise STOP.
#[test]
fn l34() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[relation(foreign_key = "id", table = "Related", error_not_blank = "ignored")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Ok(()), "L34");
}

// Conditional: mapping/parser scaffold must compile; otherwise STOP.
#[test]
fn l35() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(other::not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Ok(()), "L35");
}

#[test]
fn p01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "x".into() };
    assert_eq!(entity.validate(), Ok(()), "P01");
}

#[test]
fn p02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Ok(()), "P02");
}

#[test]
fn p03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank = false)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Ok(()), "P03");
}
