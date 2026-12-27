// VAL-001-02a: static review only; all cases NotRun.
use rquery_orm::{Entity, Validatable};

#[test]
fn r01() {
    #[derive(Entity, Debug)]
    #[table(name = "Users")]
    struct Fixture {
        #[key(is_identity = true)]
        id: i32,
        #[column(not_blank)]
        label: String,
    }
    let entity = Fixture { id: 1, label: " ".into() };
    assert_eq!(entity.validate(), Err(vec!["label cannot be blank".to_string()]), "R01");
}
