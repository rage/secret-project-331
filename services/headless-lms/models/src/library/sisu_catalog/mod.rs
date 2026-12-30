//! Sisu course setup checks: which Sisu catalog configurations keep a completion we send from
//! becoming a full course unit attainment. `documents` reads stored Kori documents, `checks` turns
//! them into findings, and `fixtures` is the mock Sisu catalog.

pub mod checks;
pub mod documents;
pub mod fixtures;
pub mod snapshot;
