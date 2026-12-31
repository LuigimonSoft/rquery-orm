use rquery_orm::{Entity, Validatable};

#[test]
fn bs01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "ab".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS01 mutated");
    assert_eq!(actual, Ok(()), "BS01");
}

#[test]
fn bs02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "AB".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS02 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS02");
}

#[test]
fn bs03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "aab".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS03 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS03");
}

#[test]
fn bs04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = " a ")]
        v: String,
    }
    let entity = Fixture { id: 1, v: " a ".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS04 mutated");
    assert_eq!(actual, Ok(()), "BS04");
}

#[test]
fn bs05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = " a ")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS05 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS05");
}

#[test]
fn bs06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS06 mutated");
    assert_eq!(actual, Ok(()), "BS06");
}

#[test]
fn bs07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS07 mutated");
    assert_eq!(actual, Ok(()), "BS07");
}

#[test]
fn bs08() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS08 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS08");
}

#[test]
fn bs09() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab")]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: Some("ab".into()) };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS09 mutated");
    assert_eq!(actual, Ok(()), "BS09");
}

#[test]
fn bs10() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab", allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: Some("x".into()) };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS10 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS10");
}

#[test]
fn bs11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab", allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS11 mutated");
    assert_eq!(actual, Ok(()), "BS11");
}

#[test]
fn bs12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab", required, allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS12 mutated");
    assert_eq!(actual, Err(vec!["v is required".to_string()]), "BS12");
}

#[test]
fn bs13() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = r"é")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "\u{e9}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS13 mutated");
    assert_eq!(actual, Ok(()), "BS13");
}

#[test]
fn bs14() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "\u{e9}")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "e\u{301}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS14 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS14");
}

#[test]
fn bs15() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "a.*\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a.*\0b".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS15 mutated");
    assert_eq!(actual, Ok(()), "BS15");
}

#[test]
fn bs16() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "a.*\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "axxb".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS16 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "BS16");
}

#[test]
fn bs17() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS17 mutated");
    assert_eq!(actual, Ok(()), "BS17");
}

#[test]
fn bs18() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "ab", name = "db_v", error_starts_with = "CUSTOM")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BS18 mutated");
    assert_eq!(actual, Err(vec!["CUSTOM".to_string()]), "BS18");
}

#[test]
fn be01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "ab".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE01 mutated");
    assert_eq!(actual, Ok(()), "BE01");
}

#[test]
fn be02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "AB".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE02 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE02");
}

#[test]
fn be03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "aba".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE03 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE03");
}

#[test]
fn be04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = " a ")]
        v: String,
    }
    let entity = Fixture { id: 1, v: " a ".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE04 mutated");
    assert_eq!(actual, Ok(()), "BE04");
}

#[test]
fn be05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = " a ")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE05 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE05");
}

#[test]
fn be06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE06 mutated");
    assert_eq!(actual, Ok(()), "BE06");
}

#[test]
fn be07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE07 mutated");
    assert_eq!(actual, Ok(()), "BE07");
}

#[test]
fn be08() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE08 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE08");
}

#[test]
fn be09() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab")]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: Some("ab".into()) };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE09 mutated");
    assert_eq!(actual, Ok(()), "BE09");
}

#[test]
fn be10() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab", allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: Some("x".into()) };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE10 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE10");
}

#[test]
fn be11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab", allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE11 mutated");
    assert_eq!(actual, Ok(()), "BE11");
}

#[test]
fn be12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab", required, allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE12 mutated");
    assert_eq!(actual, Err(vec!["v is required".to_string()]), "BE12");
}

#[test]
fn be13() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = r"é")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "\u{e9}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE13 mutated");
    assert_eq!(actual, Ok(()), "BE13");
}

#[test]
fn be14() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "\u{e9}")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "e\u{301}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE14 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE14");
}

#[test]
fn be15() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "a.*\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a.*\0b".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE15 mutated");
    assert_eq!(actual, Ok(()), "BE15");
}

#[test]
fn be16() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "a.*\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "axxb".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE16 mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "BE16");
}

#[test]
fn be17() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE17 mutated");
    assert_eq!(actual, Ok(()), "BE17");
}

#[test]
fn be18() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ends_with = "ab", name = "db_v", error_ends_with = "CUSTOM")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BE18 mutated");
    assert_eq!(actual, Err(vec!["CUSTOM".to_string()]), "BE18");
}

#[test]
fn bc01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "ab".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC01 mutated");
    assert_eq!(actual, Ok(()), "BC01");
}

#[test]
fn bc02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "AB".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC02 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC02");
}

#[test]
fn bc03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a-b".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC03 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC03");
}

#[test]
fn bc04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = " a ")]
        v: String,
    }
    let entity = Fixture { id: 1, v: " a ".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC04 mutated");
    assert_eq!(actual, Ok(()), "BC04");
}

#[test]
fn bc05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = " a ")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC05 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC05");
}

#[test]
fn bc06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC06 mutated");
    assert_eq!(actual, Ok(()), "BC06");
}

#[test]
fn bc07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC07 mutated");
    assert_eq!(actual, Ok(()), "BC07");
}

#[test]
fn bc08() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC08 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC08");
}

#[test]
fn bc09() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab")]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: Some("ab".into()) };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC09 mutated");
    assert_eq!(actual, Ok(()), "BC09");
}

#[test]
fn bc10() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab", allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: Some("x".into()) };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC10 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC10");
}

#[test]
fn bc11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab", allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC11 mutated");
    assert_eq!(actual, Ok(()), "BC11");
}

#[test]
fn bc12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab", required, allow_null)]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC12 mutated");
    assert_eq!(actual, Err(vec!["v is required".to_string()]), "BC12");
}

#[test]
fn bc13() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = r"é")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "\u{e9}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC13 mutated");
    assert_eq!(actual, Ok(()), "BC13");
}

#[test]
fn bc14() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "\u{e9}")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "e\u{301}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC14 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC14");
}

#[test]
fn bc15() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "a.*\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "a.*\0b".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC15 mutated");
    assert_eq!(actual, Ok(()), "BC15");
}

#[test]
fn bc16() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "a.*\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "axxb".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC16 mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "BC16");
}

#[test]
fn bc17() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC17 mutated");
    assert_eq!(actual, Ok(()), "BC17");
}

#[test]
fn bc18() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "ab", name = "db_v", error_contains = "CUSTOM")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "BC18 mutated");
    assert_eq!(actual, Err(vec!["CUSTOM".to_string()]), "BC18");
}

#[test]
fn b19() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "b", ends_with = "z", starts_with = "a")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "B19 mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string(), "v has invalid suffix".to_string(), "v is missing required substring".to_string()]), "B19");
}

#[test]
fn b20() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "b", ends_with = "z", starts_with = "a")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "abz".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "B20 mutated");
    assert_eq!(actual, Ok(()), "B20");
}

#[test]
fn b21() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(contains = "b", ends_with = "z", starts_with = "a")]
        v: Option<String>,
    }
    let entity = Fixture { id: 1, v: None };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "B21 mutated");
    assert_eq!(actual, Err(vec!["v cannot be null".to_string()]), "B21");
}

#[test]
fn b22() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, max_length = 0, min_length = 1, regex = "^a$", not_blank, one_of("a"), starts_with = "a", ends_with = "a", contains = "a")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "" .into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "B22 mutated");
    assert_eq!(actual, Err(vec!["v is required".to_string(), "v below min length 1".to_string(), "v has invalid format".to_string(), "v cannot be blank".to_string(), "v is not an allowed value".to_string(), "v has invalid prefix".to_string(), "v has invalid suffix".to_string(), "v is missing required substring".to_string()]), "B22");
}

#[test]
fn b23() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_empty = false, min_length = 1, regex = "^a$", not_blank, one_of("a"), starts_with = "a", ends_with = "a", contains = "a")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "" .into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "B23 mutated");
    assert_eq!(actual, Err(vec!["v cannot be empty".to_string(), "v below min length 1".to_string(), "v has invalid format".to_string(), "v cannot be blank".to_string(), "v is not an allowed value".to_string(), "v has invalid prefix".to_string(), "v has invalid suffix".to_string(), "v is missing required substring".to_string()]), "B23");
}

#[test]
fn b24() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = false)]
        #[column(name = "db_v", ignore_in_update, starts_with = "a")]
        v: String,
        #[column(ignore, ignore_in_insert, ignore_in_update, ignore_in_delete, ends_with = "z")]
        other: String,
    }
    let entity = Fixture { v: "x".into(), other: "x".into() };
    let before = (entity.v.clone(), entity.other.clone());
    let actual = entity.validate();
    assert_eq!((entity.v.clone(), entity.other.clone()), before, "B24 mutated");
    assert_eq!(actual, Err(vec!["db_v has invalid prefix".to_string(), "other has invalid suffix".to_string()]), "B24");
}

#[test]
fn b25() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(starts_with = "a", ends_with = "z", contains = "b", error_starts_with = "", error_ends_with = "\u{c9}", error_contains = "a\0b")]
        v: String,
    }
    let entity = Fixture { id: 1, v: "x".into() };
    let before = (entity.id.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.v.clone()), before, "B25 mutated");
    assert_eq!(actual, Err(vec!["".to_string(), "É".to_string(), "a\0b".to_string()]), "B25");
}

#[test]
fn b26() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        plain: String,
        #[column(required, other::starts_with = "a", other::ends_with = "z", other::contains = "b", other::error_starts_with = "Q", other(starts_with = "a", ends_with = "z", contains = "b", error_ends_with = "N", error_contains = "N"), contains_legacy = "b")]
        v: String,
    }
    let entity = Fixture { id: 1, plain: "".into(), v: "x".into() };
    let before = (entity.id.clone(), entity.plain.clone(), entity.v.clone());
    let actual = entity.validate();
    assert_eq!((entity.id.clone(), entity.plain.clone(), entity.v.clone()), before, "B26 mutated");
    assert_eq!(actual, Ok(()), "B26");
}

