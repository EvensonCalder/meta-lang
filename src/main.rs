// @scope.file bin.mela
// @hash sha256:006c10e977756a39
// @ref default cli.dispatch sha256:03743ea208ae7d20
// Entrypoint binary for `mela` (auto AST + universal directive mode).

use std::process::ExitCode;

fn main() -> ExitCode {
    meta_lang::cli::run_cli(false, "mela")
}
