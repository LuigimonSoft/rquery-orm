#![allow(dead_code)]
pub(crate) fn strict_config(host: &str, port: u16, database: &str, user: &str, password: &str) -> tokio_postgres::Config {
    let mut c = tokio_postgres::Config::new();
    c.host(host).port(port).dbname(database).user(user).password(password)
        .ssl_mode(tokio_postgres::config::SslMode::Require);
    c
}
pub(crate) fn connector() -> Result<postgres_native_tls::MakeTlsConnector, native_tls::Error> {
    native_tls::TlsConnector::builder().build().map(postgres_native_tls::MakeTlsConnector::new)
}
