// VAL-001-02a candidate positive coverage P04–P27 (NotRun).
extern crate alloc;
use rquery_orm::{Entity, Validatable};

#[test]
fn p04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank = true)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P04");
}

#[test]
fn p05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "\t\n".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P05");
}

#[test]
fn p06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "\u{00a0}".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P06");
}

#[test]
fn p07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "\u{200b}".into() };
    assert_eq!(entity.validate(), Ok(()), "P07");
}

#[test]
fn p08() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " é ".into() };
    assert_eq!(entity.validate(), Ok(()), "P08");
}

#[test]
fn p09() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: "e\u{0301}".into() };
    assert_eq!(entity.validate(), Ok(()), "P09");
}

#[test]
fn p10() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "display_name", not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["display_name cannot be blank".to_string()]), "P10");
}

#[test]
fn p11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, error_not_blank = "custom blank")]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["custom blank".to_string()]), "P11");
}

#[test]
fn p12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, error_not_blank = "")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["".to_string()]), "P12");
}

#[test]
fn p13() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(error_not_blank = r"a\b", not_blank = true)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["a\\b".to_string()]), "P13");
}

#[test]
fn p14() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, allow_null = true)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Ok(()), "P14");
}

#[test]
fn p15() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Err(vec!["label cannot be null".to_string()]), "P15");
}

#[test]
fn p16() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, required, allow_null = true)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: None };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string()]), "P16");
}

#[test]
fn p17() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: Some(" ".into()) };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P17");
}

#[test]
fn p18() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: Some("x".into()) };
    assert_eq!(entity.validate(), Ok(()), "P18");
}

#[test]
fn p19() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, allow_empty = false)]
        label: Option<String>,
    }
    let entity = Fixture { id: 1, label: Some("".into()) };
    assert_eq!(entity.validate(), Err(vec!["label cannot be empty".to_string(), "label cannot be blank".to_string()]), "P19");
}

#[test]
fn p20() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, required, allow_empty = false, min_length = 1, regex = "^x$")]
        label: String,
    }
    let entity = Fixture { id: 1, label: "".into() };
    assert_eq!(entity.validate(), Err(vec!["label is required".to_string(), "label below min length 1".to_string(), "label has invalid format".to_string(), "label cannot be blank".to_string()]), "P20");
}

#[test]
fn p21() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, max_length = 0, min_length = 2, regex = "^x$")]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["label exceeds max length 0".to_string(), "label below min length 2".to_string(), "label has invalid format".to_string(), "label cannot be blank".to_string()]), "P21");
}

#[test]
fn p22() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank, required)]
        first: String,
        #[column(not_blank)]
        second: String,
    }
    let entity = Fixture { id: 1, first: "".into(), second: "".into() };
    assert_eq!(entity.validate(), Err(vec!["first is required".to_string(), "first cannot be blank".to_string(), "second cannot be blank".to_string()]), "P22");
}

#[test]
fn p23() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ignore, not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P23");
}

#[test]
fn p24() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ignore_in_insert, ignore_in_update, not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P24");
}

#[test]
fn p25() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(name = "key_label")]
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["key_label cannot be blank".to_string()]), "P25");
}

#[test]
fn p26() {
    #[derive(Entity, Debug)]
    #[table(name = "Users", sqlite)]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: std::string::String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P26");
}

#[test]
fn p27() {
    #[derive(Entity, Debug)]
    #[table(name = "Users", sqlite)]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: alloc::string::String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "P27");
}
