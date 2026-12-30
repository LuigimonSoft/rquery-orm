use rquery_orm::{Entity, Validatable};

#[test]
fn b01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Pending", "Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Pending".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B01");
    assert_eq!(entity.status, before, "B01 status mutated");
}

#[test]
fn b02() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Pending", "Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Paid".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B02");
    assert_eq!(entity.status, before, "B02 status mutated");
}

#[test]
fn b03() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Pending", "Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "pending".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B03");
    assert_eq!(entity.status, before, "B03 status mutated");
}

#[test]
fn b04() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Pending", "Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Paid ".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B04");
    assert_eq!(entity.status, before, "B04 status mutated");
}

#[test]
fn b05() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("", "Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B05");
    assert_eq!(entity.status, before, "B05 status mutated");
}

#[test]
fn b06() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B06");
    assert_eq!(entity.status, before, "B06 status mutated");
}

#[test]
fn b07() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of(" ", "Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: " ".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B07");
    assert_eq!(entity.status, before, "B07 status mutated");
}

#[test]
fn b08a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("\u{e9}"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "\u{e9}".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B08a");
    assert_eq!(entity.status, before, "B08a status mutated");
}

#[test]
fn b08b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("\u{e9}"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "e\u{301}".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B08b");
    assert_eq!(entity.status, before, "B08b status mutated");
}

#[test]
fn b09a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("a+b", "quote\""))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "a+b".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B09a");
    assert_eq!(entity.status, before, "B09a status mutated");
}

#[test]
fn b09b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("a+b", "quote\""))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "ab".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B09b");
    assert_eq!(entity.status, before, "B09b status mutated");
}

#[test]
fn b10a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of(r"a\b"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "a\\b".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B10a");
    assert_eq!(entity.status, before, "B10a status mutated");
}

#[test]
fn b10b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"), error_one_of = "")]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["".to_string()]), "B10b");
    assert_eq!(entity.status, before, "B10b status mutated");
}

#[test]
fn b11() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "Status", one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["Status is not an allowed value".to_string()]), "B11");
    assert_eq!(entity.status, before, "B11 status mutated");
}

#[test]
fn b12() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"), error_one_of = r"custom\message")]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["custom\\message".to_string()]), "B12");
    assert_eq!(entity.status, before, "B12 status mutated");
}

#[test]
fn b13a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: Some("Paid".into()) };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B13a");
    assert_eq!(entity.status, before, "B13a status mutated");
}

#[test]
fn b13b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: Some("Other".into()) };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B13b");
    assert_eq!(entity.status, before, "B13b status mutated");
}

#[test]
fn b14a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: None };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B14a");
    assert_eq!(entity.status, before, "B14a status mutated");
}

#[test]
fn b14b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: None };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status cannot be null".to_string()]), "B14b");
    assert_eq!(entity.status, before, "B14b status mutated");
}

#[test]
fn b14c() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, allow_null, one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: None };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is required".to_string()]), "B14c");
    assert_eq!(entity.status, before, "B14c status mutated");
}

#[test]
fn b15a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, min_length = 1, regex = "^x$", not_blank, one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: Some("".into()) };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is required".to_string(), "status below min length 1".to_string(), "status has invalid format".to_string(), "status cannot be blank".to_string(), "status is not an allowed value".to_string()]), "B15a");
    assert_eq!(entity.status, before, "B15a status mutated");
}

#[test]
fn b15b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(max_length = 1, min_length = 3, regex = "^x$", not_blank, one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "  ".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status exceeds max length 1".to_string(), "status below min length 3".to_string(), "status has invalid format".to_string(), "status cannot be blank".to_string(), "status is not an allowed value".to_string()]), "B15b");
    assert_eq!(entity.status, before, "B15b status mutated");
}

#[test]
fn b16a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "State", required, min_length = 1, regex = "^x$", not_blank, one_of("Paid"))]
        status: String,
        #[column(required)]
        legacy: String,
    }
    let entity = Fixture { id: 1, status: "".into(), legacy: "".into() };
    let before = entity.status.clone();
    let legacy_before = entity.legacy.clone();
    assert_eq!(entity.validate(), Err(vec!["State is required".to_string(), "State below min length 1".to_string(), "State has invalid format".to_string(), "State cannot be blank".to_string(), "State is not an allowed value".to_string(), "legacy is required".to_string()]), "B16a");
    assert_eq!(entity.status, before, "B16a status mutated");
    assert_eq!(entity.legacy, legacy_before, "B16a legacy mutated");
}

#[test]
fn b16b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid"), not_blank, regex = "^x$", min_length = 1, required, name = "State")]
        status: String,
        #[column(required)]
        legacy: String,
    }
    let entity = Fixture { id: 1, status: "".into(), legacy: "".into() };
    let before = entity.status.clone();
    let legacy_before = entity.legacy.clone();
    assert_eq!(entity.validate(), Err(vec!["State is required".to_string(), "State below min length 1".to_string(), "State has invalid format".to_string(), "State cannot be blank".to_string(), "State is not an allowed value".to_string(), "legacy is required".to_string()]), "B16b");
    assert_eq!(entity.status, before, "B16b status mutated");
    assert_eq!(entity.legacy, legacy_before, "B16b legacy mutated");
}

#[test]
fn b17a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("v01", "v02", "v03", "v04", "v05", "v06", "v07", "v08", "v09", "v10", "v11", "v12", "v13", "v14", "v15", "v16", "v17", "v18", "v19", "v20", "v21", "v22", "v23", "v24", "v25", "v26", "v27", "v28", "v29", "v30", "v31", "v32", "v33", "v34", "v35", "v36", "v37", "v38", "v39", "v40", "v41", "v42", "v43", "v44", "v45", "v46", "v47", "v48", "v49", "v50", "v51", "v52", "v53", "v54", "v55", "v56", "v57", "v58", "v59", "v60", "v61", "v62", "v63", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B17a");
    assert_eq!(entity.status, before, "B17a status mutated");
}

#[test]
fn b17b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("v01", "v02", "v03", "v04", "v05", "v06", "v07", "v08", "v09", "v10", "v11", "v12", "v13", "v14", "v15", "v16", "v17", "v18", "v19", "v20", "v21", "v22", "v23", "v24", "v25", "v26", "v27", "v28", "v29", "v30", "v31", "v32", "v33", "v34", "v35", "v36", "v37", "v38", "v39", "v40", "v41", "v42", "v43", "v44", "v45", "v46", "v47", "v48", "v49", "v50", "v51", "v52", "v53", "v54", "v55", "v56", "v57", "v58", "v59", "v60", "v61", "v62", "v63", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}x".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B17b");
    assert_eq!(entity.status, before, "B17b status mutated");
}

#[test]
fn b18() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_empty = false, one_of(""))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status cannot be empty".to_string()]), "B18");
    assert_eq!(entity.status, before, "B18 status mutated");
}

#[test]
fn b19a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: Some("".into()) };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B19a");
    assert_eq!(entity.status, before, "B19a status mutated");
}

#[test]
fn b19b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, one_of("Paid"))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: None };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B19b");
    assert_eq!(entity.status, before, "B19b status mutated");
}

#[test]
fn b19c() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null, one_of(""))]
        status: Option<String>,
    }
    let entity = Fixture { id: 1, status: Some("".into()) };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B19c");
    assert_eq!(entity.status, before, "B19c status mutated");
}

#[test]
fn b20a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("a\0b"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "a\0b".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B20a");
    assert_eq!(entity.status, before, "B20a status mutated");
}

#[test]
fn b20b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("a\0b"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "ab".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B20b");
    assert_eq!(entity.status, before, "B20b status mutated");
}

#[test]
fn b21() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(one_of("Paid",))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Paid".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B21");
    assert_eq!(entity.status, before, "B21 status mutated");
}

#[test]
fn b22a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ignore, one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B22a");
    assert_eq!(entity.status, before, "B22a status mutated");
}

#[test]
fn b22b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(ignore_in_insert, ignore_in_update, ignore_in_delete, one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B22b");
    assert_eq!(entity.status, before, "B22b status mutated");
}

#[test]
fn b23() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = false)]
        #[column(one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B23");
    assert_eq!(entity.status, before, "B23 status mutated");
}

#[test]
fn b24() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B24");
    assert_eq!(entity.status, before, "B24 status mutated");
}

#[test]
fn b25a() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(other::one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B25a");
    assert_eq!(entity.status, before, "B25a status mutated");
}

#[test]
fn b25b() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(other(one_of("Paid")))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B25b");
    assert_eq!(entity.status, before, "B25b status mutated");
}

#[test]
fn b25c() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(other::error_one_of = "x")]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B25c");
    assert_eq!(entity.status, before, "B25c status mutated");
}

#[test]
fn b25d() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(other(error_one_of = "x"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B25d");
    assert_eq!(entity.status, before, "B25d status mutated");
}

#[test]
fn b25e() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(::one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B25e");
    assert_eq!(entity.status, before, "B25e status mutated");
}

#[test]
fn b25f() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(::error_one_of = "x")]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B25f");
    assert_eq!(entity.status, before, "B25f status mutated");
}

#[test]
fn b26() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[relation(foreign_key = "id", table = "Related")]
        #[column()]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B26");
    assert_eq!(entity.status, before, "B26 status mutated");
}

#[test]
fn b27() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[relation(foreign_key = "id", table = "Related", one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "Other".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Ok(()), "B27");
    assert_eq!(entity.status, before, "B27 status mutated");
}

#[test]
fn b28() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required =)]
        #[column(one_of("Paid"))]
        status: String,
    }
    let entity = Fixture { id: 1, status: "".into() };
    let before = entity.status.clone();
    assert_eq!(entity.validate(), Err(vec!["status is not an allowed value".to_string()]), "B28");
    assert_eq!(entity.status, before, "B28 status mutated");
}
