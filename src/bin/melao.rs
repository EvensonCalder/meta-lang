// @scope.file bin.melao
// @hash sha256:569c593f7c5f94ad
// @ref default cli.dispatch sha256:d6b21e13bcc6ffeb
// Entrypoint binary for `melao` (`--zero` language-agnostic mode).

use std::process::ExitCode;

fn main() -> ExitCode {
    meta_lang::cli::run_cli(true, "melao")
}
