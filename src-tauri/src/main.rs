// Не открывать консольное окно на Windows в релизной сборке. Не удалять.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    mpt_app::init_tracing();
    match mpt_app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            tracing::error!(error = %err, "failed to run the application");
            ExitCode::FAILURE
        }
    }
}
