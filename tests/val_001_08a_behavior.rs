use rquery_orm::{Entity, Validatable};
use std::sync::atomic::{AtomicUsize, Ordering};

// Isolated test counters verify generated call cardinality, not a product side-effect guarantee.
static REUSE_CALLS: AtomicUsize = AtomicUsize::new(0);
fn réutilisable(_: &str) -> bool { REUSE_CALLS.fetch_add(1, Ordering::SeqCst); false }

mod reuse_control {
    use super::*;
    pub(super) fn observe() -> Result<(), Vec<String>> {
        #[derive(Entity, Debug)]
        #[table(name = "Users")]
        struct Fixture {
            #[key(is_identity = true)]
            id: i32,
            #[column(custom = "super::réutilisable")]
            label: String,
        }
        let entity = Fixture { id: 3, label: "c".into() };
        let before = (entity.id, entity.label.clone());
        let actual = entity.validate();
        assert_eq!((entity.id, entity.label.clone()), before, "nested reuse mutated");
        actual
    }
}

#[test]
fn b01_direct_string_valid() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(custom = "accepts")]
        value: String,
    }
    let entity = Fixture { id: 1, value: "ok".into() };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b01_direct_string_valid mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Ok(()), 1), "b01_direct_string_valid");
}

#[test]
fn b02_direct_false_mapped_default() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(name = "TaxNumber", custom = "accepts")]
        value: String,
    }
    let entity = Fixture { id: 1, value: "bad".into() };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b02_direct_false_mapped_default mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Err(vec!["TaxNumber fails custom validation".to_string()]), 1), "b02_direct_false_mapped_default");
}

#[test]
fn b03_custom_message() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(custom = "accepts", error_custom = "Invalid tax number")]
        value: String,
    }
    let entity = Fixture { id: 1, value: "bad".into() };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b03_custom_message mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Err(vec!["Invalid tax number".to_string()]), 1), "b03_custom_message");
}

#[test]
fn b04_optional_none_skips() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, custom = "accepts")]
        value: Option<String>,
    }
    let entity = Fixture { id: 1, value: None };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b04_optional_none_skips mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Ok(()), 0), "b04_optional_none_skips");
}

#[test]
fn b05_required_and_conditional_none_skip() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(_: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); false }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, custom = "accepts")]
        first: Option<String>,
        #[column(allow_null = true, required_when = "enabled", custom = "accepts")]
        second: Option<String>,
        enabled: bool,
    }
    let entity = Fixture { id: 1, first: None, second: None, enabled: true };
    let before = (entity.id, entity.first.clone(), entity.second.clone(), entity.enabled);
    let actual = entity.validate();
    assert_eq!((entity.id, entity.first.clone(), entity.second.clone(), entity.enabled), before, "b05_required_and_conditional_none_skip mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Err(vec!["first is required".to_string(), "second is required".to_string()]), 0), "b05_required_and_conditional_none_skip");
}

#[test]
fn b06_present_empty_after_required() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(required, custom = "accepts")]
        value: Option<String>,
    }
    let entity = Fixture { id: 1, value: Some("".into()) };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b06_present_empty_after_required mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Err(vec!["value is required".to_string(), "value fails custom validation".to_string()]), 1), "b06_present_empty_after_required");
}

#[test]
fn b07_present_option_valid() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, custom = "accepts")]
        value: Option<String>,
    }
    let entity = Fixture { id: 1, value: Some("ok".into()) };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b07_present_option_valid mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Ok(()), 1), "b07_present_option_valid");
}

#[test]
fn b08_all_legacy_before_custom() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &str) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); v == "ok" }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(max_length = 1, min_length = 3, regex = "^A$", not_blank, one_of("A"), starts_with = "A", ends_with = "A", contains = "A", custom = "accepts")]
        value: String,
    }
    let entity = Fixture { id: 1, value: "  ".into() };
    let before = (entity.id, entity.value.clone());
    let actual = entity.validate();
    assert_eq!((entity.id, entity.value.clone()), before, "b08_all_legacy_before_custom mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Err(vec!["value exceeds max length 1".to_string(), "value below min length 3".to_string(), "value has invalid format".to_string(), "value cannot be blank".to_string(), "value is not an allowed value".to_string(), "value has invalid prefix".to_string(), "value has invalid suffix".to_string(), "value is missing required substring".to_string(), "value fails custom validation".to_string()]), 1), "b08_all_legacy_before_custom");
}

#[test]
fn b09_numeric_bound_before_custom() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &i32) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); *v == 7 }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(greater_than = 0, custom = "accepts")]
        value: i32,
        #[column(allow_null = true, custom = "accepts")]
        optional: Option<i32>,
    }
    let entity = Fixture { id: 1, value: 0, optional: Some(7) };
    let before =  (entity.id, entity.value, entity.optional);
    let actual = entity.validate();
    assert_eq!( (entity.id, entity.value, entity.optional), before, "b09_numeric_bound_before_custom mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), (Err(vec!["value must be greater than 0".to_string(), "value fails custom validation".to_string()]), 2), "b09_numeric_bound_before_custom");
}

#[test]
fn b10_i64_option_all_presence() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &i64) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); *v == 7 }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(allow_null = true, custom = "accepts")]
        value: Option<i64>,
        #[column(custom = "accepts")]
        direct: i64,
    }
    let a = Fixture { id: 1, value: Some(7), direct: 7 };
    let b = Fixture { id: 2, value: Some(8), direct: 7 };
    let c = Fixture { id: 3, value: None, direct: 7 };
    let before = (a.id, a.value, a.direct, b.id, b.value, b.direct, c.id, c.value, c.direct);
    let actual = (a.validate(), b.validate(), c.validate());
    assert_eq!((a.id, a.value, a.direct, b.id, b.value, b.direct, c.id, c.value, c.direct), before, "b10_i64_option_all_presence mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), ((Ok(()), Err(vec!["value fails custom validation".to_string()]), Ok(())), 5), "b10_i64_option_all_presence");
}

#[test]
fn b11_bool_direct_and_optional() {
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    fn accepts(v: &bool) -> bool { CALLS.fetch_add(1, Ordering::SeqCst); *v }
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(custom = "accepts")]
        first: bool,
        #[column(allow_null = true, custom = "accepts")]
        second: Option<bool>,
    }
    let entity = Fixture { id: 1, first: true, second: Some(false) };
    let absent = Fixture { id: 2, first: true, second: None };
    let before = (entity.id, entity.first, entity.second, absent.id, absent.first, absent.second);
    let actual = (entity.validate(), absent.validate());
    assert_eq!((entity.id, entity.first, entity.second, absent.id, absent.first, absent.second), before, "b11_bool_direct_and_optional mutated");
    assert_eq!((actual, CALLS.load(Ordering::SeqCst)), ((Err(vec!["second fails custom validation".to_string()]), Ok(())), 3), "b11_bool_direct_and_optional");
}

#[test]
fn b12_reuse_named_paths_and_order() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(custom = "crate::réutilisable")]
        first: String,
        #[column(custom = "self::réutilisable", error_custom = "Second invalid")]
        second: String,
    }
    let entity = Fixture { id: 1, first: "a".into(), second: "b".into() };
    let before = (entity.id, entity.first.clone(), entity.second.clone());
    let actual = (entity.validate(), reuse_control::observe());
    assert_eq!((entity.id, entity.first.clone(), entity.second.clone()), before, "b12_reuse_named_paths_and_order mutated");
    assert_eq!((actual, REUSE_CALLS.load(Ordering::SeqCst)), ((Err(vec!["first fails custom validation".to_string(), "Second invalid".to_string()]), Err(vec!["label fails custom validation".to_string()])), 3), "b12_reuse_named_paths_and_order");
}
