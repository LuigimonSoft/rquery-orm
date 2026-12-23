// Preparation-only entry point. No runtime connection is authorized.
mod postgres;
mod mssql;
mod evidence;
mod capture;
mod persistence;
fn main() {
    eprintln!("H03 preparation only: execution disabled pending independent review");
    std::process::exit(2);
}
