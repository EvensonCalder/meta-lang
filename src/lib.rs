// @scope.file core.lib
// @hash sha256:00efe6f06bdbb145
// @implements spec.architecture sha256:d279535e138ccd5f
// Crate root and decoupled software, annotation-spec, and `.mela` data-spec version constants.

pub mod adapter;
pub mod cli;
pub mod config;
pub mod external;
pub mod graph;
pub mod hash;
pub mod impact;
pub mod index;
pub mod mcp;
pub mod model;
pub mod prompt;
pub mod render;
pub mod scanner;
pub mod strip;
pub mod validator;

pub const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const ANNOTATION_SPEC_VERSION: &str = "0.1";
pub const DATA_SPEC_VERSION: &str = "0.1";
pub const LONG_VERSION: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (annotation-spec 0.1, data-spec 0.1)"
);

pub fn version() -> &'static str {
    CLI_VERSION
}
