// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

fn main() {
    // With arguments it is the command line tool for hooks and agents.
    if std::env::args_os().len() > 1 {
        std::process::exit(vibedeck_cli::main());
    }
    app::run()
}
