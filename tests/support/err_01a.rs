// ERR-01a prospective causal RED oracle, no new production variants referenced.
pub(super) fn assert_classified<E>(error: &anyhow::Error, expected: &str, forbidden: &[&str])
where
    E: std::error::Error + Send + Sync + 'static,
{
    assert!(error.downcast_ref::<E>().is_some(), "unexpected existing terminal error type");
    assert_eq!(error.chain().count(), 1, "unexpected public error chain");
    for rendered in [format!("{error}"), format!("{error:?}"), format!("{error:#}"), format!("{error:#?}")] {
        for value in forbidden {
            assert!(!rendered.contains(*value), "public diagnostic was not redacted");
        }
    }
    assert_eq!(error.to_string(), expected, "ERR-01a category oracle");
}
