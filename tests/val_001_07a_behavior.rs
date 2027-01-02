use rquery_orm::{Entity, Validatable};

// VAL-001-07a behavior oracles. No database access.
#[test]
fn b01_true_string_empty() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "TaxNumber", required_when = "enabled")]
    value: String,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: "".into(), enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b01_true_string_empty mutated");
    assert_eq!(actual, Err(vec!["TaxNumber is required".to_string()]), "b01_true_string_empty");
}

#[test]
fn b02_false_string_empty() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "enabled")]
    value: String,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: "".into(), enabled: false };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b02_false_string_empty mutated");
    assert_eq!(actual, Ok(()), "b02_false_string_empty");
}

#[test]
fn b03_true_option_none() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, required_when = "enabled", error_required_when = "Tax number required")]
    value: Option<String>,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: None, enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b03_true_option_none mutated");
    assert_eq!(actual, Err(vec!["Tax number required".to_string()]), "b03_true_option_none");
}

#[test]
fn b04_true_option_empty() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, required_when = "enabled", error_required_when = "Tax number required")]
    value: Option<String>,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: Some("".into()), enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b04_true_option_empty mutated");
    assert_eq!(actual, Err(vec!["Tax number required".to_string()]), "b04_true_option_empty");
}

#[test]
fn b05_false_option_none_allowed() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, required_when = "enabled")]
    value: Option<String>,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: None, enabled: false };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b05_false_option_none_allowed mutated");
    assert_eq!(actual, Ok(()), "b05_false_option_none_allowed");
}

#[test]
fn b06_false_option_none_forbidden() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "enabled")]
    value: Option<String>,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: None, enabled: false };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b06_false_option_none_forbidden mutated");
    assert_eq!(actual, Err(vec!["value cannot be null".to_string()]), "b06_false_option_none_forbidden");
}

#[test]
fn b07_true_whitespace_blank_only() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "enabled", not_blank)]
    value: String,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: "\u{00a0}\t".into(), enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b07_true_whitespace_blank_only mutated");
    assert_eq!(actual, Err(vec!["value cannot be blank".to_string()]), "b07_true_whitespace_blank_only");
}

#[test]
fn b08_false_empty_forbidden() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_empty = false, required_when = "enabled")]
    value: String,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: "".into(), enabled: false };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b08_false_empty_forbidden mutated");
    assert_eq!(actual, Err(vec!["value cannot be empty".to_string()]), "b08_false_empty_forbidden");
}

#[test]
fn b09_true_valid_optional() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, required_when = "enabled")]
    value: Option<String>,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: Some("  VAT  ".into()), enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b09_true_valid_optional mutated");
    assert_eq!(actual, Ok(()), "b09_true_valid_optional");
}

#[test]
fn b10_unconditional_required_wins() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, allow_null = true, required_when = "enabled", error_required = "Always required", error_required_when = "Conditional only")]
    value: Option<String>,
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: None, enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b10_unconditional_required_wins mutated");
    assert_eq!(actual, Err(vec!["Always required".to_string()]), "b10_unconditional_required_wins");
}

#[test]
fn b11_forward_rust_field_reference() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "enabled", allow_empty = false, error_allow_empty = "Legacy empty", error_required_when = "Conditional empty")]
    value: String,
    #[column(name = "IsCompany")]
    enabled: bool,
    }
    let entity = Fixture { id: 1, value: "".into(), enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b11_forward_rust_field_reference mutated");
    assert_eq!(actual, Err(vec!["Conditional empty".to_string()]), "b11_forward_rust_field_reference");
}

#[test]
fn b12_independent_order() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "enabled", min_length = 1, regex = "^A$", not_blank, one_of("A"), starts_with = "A", ends_with = "A", contains = "A")]
    value: String,
    enabled: bool,
    #[column(max_length = 1, min_length = 3, regex = "^A$")]
    other: String,
    }
    let entity = Fixture { id: 1, value: "".into(), enabled: true, other: "xx".into() };
    let before = (entity.id, entity.value.clone(), entity.enabled, entity.other.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled, entity.other.clone()), before, "b12_independent_order mutated");
    assert_eq!(actual, Err(vec!["value is required".to_string(), "value below min length 1".to_string(), "value has invalid format".to_string(), "value cannot be blank".to_string(), "value is not an allowed value".to_string(), "value has invalid prefix".to_string(), "value has invalid suffix".to_string(), "value is missing required substring".to_string(), "other exceeds max length 1".to_string(), "other below min length 3".to_string(), "other has invalid format".to_string()]), "b12_independent_order");
}

#[test]
fn b13_true_none_overrides_null() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = false, required_when = "enabled", error_allow_null = "Legacy null", error_required_when = "Conditional required")]
        value: Option<String>,
        enabled: bool,
    }
    let entity = Fixture { id: 1, value: None, enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b13_true_none_overrides_null mutated");
    assert_eq!(actual, Err(vec!["Conditional required".to_string()]), "b13_true_none_overrides_null");
}

#[test]
fn b14_true_empty_unconditional_wins() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required = true, required_when = "enabled", error_required = "Legacy required", error_required_when = "Conditional required")]
        value: Option<String>,
        enabled: bool,
    }
    let entity = Fixture { id: 1, value: Some("".into()), enabled: true };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b14_true_empty_unconditional_wins mutated");
    assert_eq!(actual, Err(vec!["Legacy required".to_string()]), "b14_true_empty_unconditional_wins");
}

#[test]
fn b15_false_present_runs_later_rules() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        enabled: bool,
        #[column(required_when = "enabled", regex = "^A$", not_blank, one_of("A"), starts_with = "A", ends_with = "A", contains = "A")]
        value: String,
    }
    let entity = Fixture { id: 1, enabled: false, value: " ".into() };
    let before = (entity.id, entity.value.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.enabled), before, "b15_false_present_runs_later_rules mutated");
    assert_eq!(actual, Err(vec!["value has invalid format".to_string(), "value cannot be blank".to_string(), "value is not an allowed value".to_string(), "value has invalid prefix".to_string(), "value has invalid suffix".to_string(), "value is missing required substring".to_string()]), "b15_false_present_runs_later_rules");
}

#[test]
fn b16_unicode_trigger_true_false() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "activé")]
        value: String,
        activé: bool,
    }
    let mut entity = Fixture { id: 1, value: "".into(), activé: true };
    let before = (entity.id, entity.value.clone(), entity.activé);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.activé), before);
    assert_eq!(actual, Err(vec!["value is required".to_string()]));
    entity.activé = false;
    let before = (entity.id, entity.value.clone(), entity.activé);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone(), entity.activé), before);
    assert_eq!(actual, Ok(()));
}

#[test]
fn b17_unrelated_malformed_column_legacy_control() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Unrelated {
        #[key(is_identity = true)]
        id: i32,
        #[column(legacy = enabled > 0)]
        value: String,
        enabled: bool,
    }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Nested {
        #[key(is_identity = true)]
        id: i32,
        #[column(legacy(required_when = enabled > 0))]
        value: String,
        enabled: bool,
    }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Discarded {
        #[key(is_identity = true)]
        id: i32,
        #[column(required_when = "enabled", legacy = enabled > 0)]
        value: String,
        enabled: bool,
    }
    let a = Unrelated { id: 1, value: "".into(), enabled: true };
    let b = Nested { id: 2, value: "".into(), enabled: true };
    let c = Discarded { id: 3, value: "".into(), enabled: true };
    let before = (a.id, a.value.clone(), a.enabled, b.id, b.value.clone(), b.enabled,
                  c.id, c.value.clone(), c.enabled);
    assert_eq!((a.validate(), b.validate(), c.validate()), (Ok(()), Ok(()), Ok(())));
    assert_eq!((a.id, a.value.clone(), a.enabled, b.id, b.value.clone(), b.enabled,
                c.id, c.value.clone(), c.enabled), before);
}
