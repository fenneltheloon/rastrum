//! The `rastrum` command. Everything is in the library beside it, which the
//! desktop editor (`rastrum-editor`) uses too.

fn main() -> std::process::ExitCode {
    rastrum_cli::main()
}
