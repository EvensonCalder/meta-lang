pub mod adapter;
pub mod cli;
pub mod config;
pub mod external;
pub mod graph;
pub mod hash;
pub mod index;
pub mod model;
pub mod prompt;
pub mod render;
pub mod scanner;
pub mod validator;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
