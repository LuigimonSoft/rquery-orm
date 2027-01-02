use rquery_orm::{Entity, Validatable};
use std::sync::atomic::{AtomicUsize, Ordering};

// Field-comparison contract only; disposable in-memory entities, no DB.
#[test]
fn b01_gt_i32_boundary() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_field = "rhs")]
        value: i32,
        rhs: i32,
    }
    let entities = vec![
        Fixture { id: 1, value: 0, rhs: 0 },
        Fixture { id: 1, value: 1, rhs: 0 },
        Fixture { id: 1, value: i32::MIN, rhs: i32::MAX },
        Fixture { id: 1, value: i32::MAX, rhs: i32::MIN },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Err(vec!["value must be greater than field rhs".to_string()]), Ok(()), Err(vec!["value must be greater than field rhs".to_string()]), Ok(())], "b01_gt_i32_boundary");
}

#[test]
fn b02_gte_i64_boundary() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_or_equal_field = "rhs")]
        value: i64,
        rhs: i64,
    }
    let entities = vec![
        Fixture { id: 1, value: i64::MIN, rhs: i64::MIN },
        Fixture { id: 1, value: i64::MIN, rhs: i64::MAX },
        Fixture { id: 1, value: i64::MAX, rhs: i64::MIN },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["value must be greater than or equal to field rhs".to_string()]), Ok(())], "b02_gte_i64_boundary");
}

#[test]
fn b03_lt_i32_boundary() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than_field = "rhs")]
        value: i32,
        rhs: i32,
    }
    let entities = vec![
        Fixture { id: 1, value: i32::MAX, rhs: i32::MAX },
        Fixture { id: 1, value: i32::MIN, rhs: i32::MAX },
        Fixture { id: 1, value: 1, rhs: 0 },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Err(vec!["value must be less than field rhs".to_string()]), Ok(()), Err(vec!["value must be less than field rhs".to_string()])], "b03_lt_i32_boundary");
}

#[test]
fn b04_lte_i64_boundary() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(less_than_or_equal_field = "rhs")]
        value: i64,
        rhs: i64,
    }
    let entities = vec![
        Fixture { id: 1, value: i64::MAX, rhs: i64::MAX },
        Fixture { id: 1, value: i64::MAX, rhs: i64::MIN },
        Fixture { id: 1, value: i64::MIN, rhs: i64::MAX },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["value must be less than or equal to field rhs".to_string()]), Ok(())], "b04_lte_i64_boundary");
}

#[test]
fn b05_eq_string_exact() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(equal_to_field = "rhs")]
        value: String,
        rhs: String,
    }
    let entities = vec![
        Fixture { id: 1, value: "é".into(), rhs: "é".into() },
        Fixture { id: 1, value: "É".into(), rhs: "é".into() },
        Fixture { id: 1, value: "e\u{301}".into(), rhs: "é".into() },
        Fixture { id: 1, value: "".into(), rhs: "".into() },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["value must be equal to field rhs".to_string()]), Err(vec!["value must be equal to field rhs".to_string()]), Ok(())], "b05_eq_string_exact");
}

#[test]
fn b06_ne_string_empty() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_equal_to_field = "rhs")]
        value: String,
        rhs: String,
    }
    let entities = vec![
        Fixture { id: 1, value: "".into(), rhs: "".into() },
        Fixture { id: 1, value: "e\u{301}".into(), rhs: "é".into() },
        Fixture { id: 1, value: "a ".into(), rhs: "a".into() },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Err(vec!["value must not be equal to field rhs".to_string()]), Ok(()), Ok(())], "b06_ne_string_empty");
}

#[test]
fn b07_bool_equality() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(equal_to_field = "rhs")]
        same: bool,
        #[column(not_equal_to_field = "rhs")]
        different: bool,
        rhs: bool,
        #[column(allow_null = true, equal_to_field = "optional_rhs")]
        optional: Option<bool>,
        #[column(allow_null = true)]
        optional_rhs: Option<bool>,
    }
    let entities = vec![
        Fixture { id: 1, same: true, different: false, rhs: true, optional: Some(true), optional_rhs: Some(true) },
        Fixture { id: 1, same: false, different: true, rhs: true, optional: Some(false), optional_rhs: Some(true) },
        Fixture { id: 1, same: false, different: true, rhs: false, optional: None, optional_rhs: Some(false) },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["same must be equal to field rhs".to_string(), "different must not be equal to field rhs".to_string(), "optional must be equal to field optional_rhs".to_string()]), Ok(())], "b07_bool_equality");
}

#[test]
fn b08_integer_equality() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(equal_to_field = "rhs32")]
        first: i32,
        #[column(not_equal_to_field = "rhs64")]
        second: i64,
        rhs32: i32,
        rhs64: i64,
    }
    let entities = vec![
        Fixture { id: 1, first: i32::MIN, second: i64::MAX, rhs32: i32::MIN, rhs64: i64::MIN },
        Fixture { id: 1, first: 0, second: i64::MAX, rhs32: -1, rhs64: i64::MAX },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["first must be equal to field rhs32".to_string(), "second must not be equal to field rhs64".to_string()])], "b08_integer_equality");
}

#[test]
fn b09_direct_optional_rhs() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than_field = "rhs")]
        value: i32,
        #[column(allow_null = true)]
        rhs: Option<i32>,
    }
    let entities = vec![
        Fixture { id: 1, value: 0, rhs: None },
        Fixture { id: 1, value: 0, rhs: Some(1) },
        Fixture { id: 1, value: 2, rhs: Some(1) },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["value must be greater than field rhs".to_string()]), Ok(())], "b09_direct_optional_rhs");
}

#[test]
fn b10_optional_lhs_direct() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, less_than_field = "rhs")]
        value: Option<i64>,
        rhs: i64,
    }
    let entities = vec![
        Fixture { id: 1, value: None, rhs: 0 },
        Fixture { id: 1, value: Some(1), rhs: 0 },
        Fixture { id: 1, value: Some(-1), rhs: 0 },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["value must be less than field rhs".to_string()]), Ok(())], "b10_optional_lhs_direct");
}

#[test]
fn b11_optional_both_present_only() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, required_when = "enabled", equal_to_field = "rhs")]
        value: Option<String>,
        #[column(allow_null = true)]
        rhs: Option<String>,
        enabled: bool,
    }
    let entities = vec![
        Fixture { id: 1, value: None, rhs: None, enabled: false },
        Fixture { id: 1, value: None, rhs: Some("a".into()), enabled: false },
        Fixture { id: 1, value: Some("a".into()), rhs: None, enabled: false },
        Fixture { id: 1, value: Some("".into()), rhs: Some("a".into()), enabled: true },
        Fixture { id: 1, value: Some("a".into()), rhs: Some("a".into()), enabled: true },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Ok(()), Ok(()), Err(vec!["value is required".to_string(), "value must be equal to field rhs".to_string()]), Ok(())], "b11_optional_both_present_only");
}

#[test]
fn b12_legacy_presence_none_control() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, equal_to_field = "rhs")]
        first: Option<String>,
        #[column(allow_null = true, required_when = "enabled", not_equal_to_field = "rhs")]
        second: Option<String>,
        #[column(allow_null = false)]
        rhs: Option<String>,
        enabled: bool,
    }
    let entities = vec![
        Fixture { id: 1, first: None, second: None, rhs: Some("a".into()), enabled: true },
        Fixture { id: 1, first: None, second: None, rhs: None, enabled: false },
        Fixture { id: 1, first: Some("a".into()), second: Some("b".into()), rhs: None, enabled: true },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Err(vec!["first is required".to_string(), "second is required".to_string()]), Err(vec!["first is required".to_string(), "rhs cannot be null".to_string()]), Err(vec!["rhs cannot be null".to_string()])], "b12_legacy_presence_none_control");
}

#[test]
fn b13_mapped_name_and_override() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "Lower", greater_than_field = "rhs")]
        value: i32,
        #[column(less_than_or_equal_field = "rhs", error_less_than_or_equal_field = "Limit exceeded")]
        other: i32,
        #[column(name = "Upper")]
        rhs: i32,
    }
    let entities = vec![
        Fixture { id: 1, value: 0, other: 2, rhs: 1 },
        Fixture { id: 1, value: 2, other: 0, rhs: 1 },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Err(vec!["Lower must be greater than field rhs".to_string(), "Limit exceeded".to_string()]), Ok(())], "b13_mapped_name_and_override");
}

#[test]
fn b14_all_comparisons_before_custom() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn reject(_: &i32) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); false }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than = 2, not_equal_to_field = "ne", equal_to_field = "eq", less_than_or_equal_field = "lte", less_than_field = "lt", greater_than_or_equal_field = "gte", greater_than_field = "gt", custom = "reject")]
        value: i32,
        gt: i32,
        gte: i32,
        lt: i32,
        lte: i32,
        eq: i32,
        ne: i32,
    }
    let entities = vec![
        Fixture { id: 1, value: 1, gt: 2, gte: 2, lt: 0, lte: 0, eq: 2, ne: 1 },
    ];
    let mut actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    static STRING_CALLS: AtomicUsize = AtomicUsize::new(0);
    fn reject_string(_: &str) -> bool {
        STRING_CALLS.fetch_add(1, Ordering::SeqCst);
        false
    }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct TextFixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, not_blank, equal_to_field = "rhs", custom = "reject_string")]
        value: String,
        rhs: String,
    }
    let text = TextFixture { id: 2, value: "".into(), rhs: "a".into() };
    let before = format!("{:?}", text);
    actual.push(text.validate());
    assert_eq!(format!("{:?}", text), before, "string validation mutated entity");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst), STRING_CALLS.load(Ordering::SeqCst)), (vec![Err(vec!["value must be greater than 2".to_string(), "value must be greater than field gt".to_string(), "value must be greater than or equal to field gte".to_string(), "value must be less than field lt".to_string(), "value must be less than or equal to field lte".to_string(), "value must be equal to field eq".to_string(), "value must not be equal to field ne".to_string(), "value fails custom validation".to_string()]), Err(vec!["value is required".to_string(), "value cannot be blank".to_string(), "value must be equal to field rhs".to_string(), "value fails custom validation".to_string()])], 1, 1), "b14_all_comparisons_before_custom");
}

#[test]
fn b15_unicode_reciprocal_and_forward() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(equal_to_field = "référence")]
        value: String,
        #[column(equal_to_field = "value")]
        référence: String,
    }
    let entities = vec![
        Fixture { id: 1, value: "a".into(), référence: "a".into() },
        Fixture { id: 1, value: "a".into(), référence: "b".into() },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["value must be equal to field référence".to_string(), "référence must be equal to field value".to_string()])], "b15_unicode_reciprocal_and_forward");
}

#[test]
fn b16_unrelated_legacy_control() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, not_blank)]
        name: String,
        #[column(allow_null = true)]
        nothing: Option<String>,
        #[column(legacy_rule = 1 < 2)]
        unrelated: String,
        #[column(legacy(greater_than_field = rhs > 0))]
        nested: i32,
        #[column(greater_than_field = "rhs", legacy_rule = rhs > 0)]
        discarded: i32,
        rhs: i32,
    }
    let entities = vec![
        Fixture { id: 1, name: "ok".into(), nothing: None, unrelated: "".into(), nested: 0, discarded: 0, rhs: 1 },
        Fixture { id: 1, name: " ".into(), nothing: None, unrelated: "".into(), nested: 0, discarded: 0, rhs: 1 },
    ];
    let actual: Vec<_> = entities.iter().map(|entity| {
        let before = format!("{:?}", entity);
        let result = entity.validate();
        assert_eq!(format!("{:?}", entity), before, "validation mutated entity");
        result
    }).collect();
    assert_eq!(actual, vec![Ok(()), Err(vec!["name cannot be blank".to_string()])], "b16_unrelated_legacy_control");
}

