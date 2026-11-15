// @scope.file bin.mela
// @hash sha256:006c10e977756a39
// @ref default cli.dispatch sha256:ec3285437521aa1f
// Entrypoint binary for `mela` (auto AST + universal directive mode).

use std::process::ExitCode;

fn main() -> ExitCode {
    meta_lang::cli::run_cli(false, "mela")
}
