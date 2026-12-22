#![allow(dead_code)]
pub(crate) fn strict_config(host: &str, port: u16, database: &str, user: &str, password: &str) -> tiberius::Config {
    let mut c = tiberius::Config::new();
    c.host(host);
    c.port(port);
    c.database(database);
    c.authentication(tiberius::AuthMethod::sql_server(user, password));
    c.encryption(tiberius::EncryptionLevel::Required);
    c
}
