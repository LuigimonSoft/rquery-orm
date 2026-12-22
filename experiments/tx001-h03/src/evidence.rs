#![allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Disposition { Pass, Fail, Blocked, NotRun }
pub(crate) const CONNECT_SECONDS: u64 = 15;
pub(crate) const QUERY_SECONDS: u64 = 5;
pub(crate) const CLOSE_SECONDS: u64 = 10;
pub(crate) const GLOBAL_SECONDS: u64 = 180;
