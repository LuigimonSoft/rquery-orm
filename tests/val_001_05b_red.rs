use rquery_orm::{Entity, Validatable};

#[derive(Entity, Debug)]
#[table(name = "Users")]
struct StartsFixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(starts_with = "ab")]
    v: String,
}

#[derive(Entity, Debug)]
#[table(name = "Users")]
struct EndsFixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(ends_with = "ab")]
    v: String,
}

#[derive(Entity, Debug)]
#[table(name = "Users")]
struct ContainsFixture {
    #[key(is_identity = true)]
    id: i32,
    #[column(contains = "ab")]
    v: String,
}

#[test]
fn rs() {
    let entity = StartsFixture { id: 1, v: "zab".into() };
    let before = entity.v.clone();
    let actual = entity.validate();
    assert_eq!(entity.v, before, "RS value mutated");
    assert_eq!(entity.id, 1, "RS id mutated");
    assert_eq!(actual, Err(vec!["v has invalid prefix".to_string()]), "RS");
}

#[test]
fn re() {
    let entity = EndsFixture { id: 1, v: "abz".into() };
    let before = entity.v.clone();
    let actual = entity.validate();
    assert_eq!(entity.v, before, "RE value mutated");
    assert_eq!(entity.id, 1, "RE id mutated");
    assert_eq!(actual, Err(vec!["v has invalid suffix".to_string()]), "RE");
}

#[test]
fn rc() {
    let entity = ContainsFixture { id: 1, v: "azb".into() };
    let before = entity.v.clone();
    let actual = entity.validate();
    assert_eq!(entity.v, before, "RC value mutated");
    assert_eq!(entity.id, 1, "RC id mutated");
    assert_eq!(actual, Err(vec!["v is missing required substring".to_string()]), "RC");
}

#[test]
fn cs() {
    let entity = StartsFixture { id: 1, v: "abz".into() };
    let before = entity.v.clone();
    let actual = entity.validate();
    assert_eq!(entity.v, before, "CS value mutated");
    assert_eq!(entity.id, 1, "CS id mutated");
    assert_eq!(actual, Ok(()), "CS");
}

#[test]
fn ce() {
    let entity = EndsFixture { id: 1, v: "zab".into() };
    let before = entity.v.clone();
    let actual = entity.validate();
    assert_eq!(entity.v, before, "CE value mutated");
    assert_eq!(entity.id, 1, "CE id mutated");
    assert_eq!(actual, Ok(()), "CE");
}

#[test]
fn cc() {
    let entity = ContainsFixture { id: 1, v: "zabz".into() };
    let before = entity.v.clone();
    let actual = entity.validate();
    assert_eq!(entity.v, before, "CC value mutated");
    assert_eq!(entity.id, 1, "CC id mutated");
    assert_eq!(actual, Ok(()), "CC");
}
