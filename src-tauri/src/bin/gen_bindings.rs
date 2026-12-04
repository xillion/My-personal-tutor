//! Генерация TS-привязок из `mpt_app::specta_builder()` (`just gen`, ADR-23).
//!
//! Пишет `src/lib/ipc/bindings.ts`. Окно и event loop не создаются: бинарь работает без
//! дисплея (CI).

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let relative = mpt_app::BINDINGS_PATH;
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(relative);
    match mpt_app::export_bindings(&path) {
        Ok(()) => {
            println!("gen_bindings: wrote {relative}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("gen_bindings: failed to export {}: {err}", path.display());
            ExitCode::FAILURE
        }
    }
}
