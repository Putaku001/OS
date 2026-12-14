#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    match percival_core::stellar::run_mock() {
        Ok(()) => ExitCode::SUCCESS,
        Err(_error) => {
            #[cfg(debug_assertions)]
            eprintln!("Stellar: {_error:#}");
            ExitCode::FAILURE
        }
    }
}
