use std::{path::Path, process::Command};

// Cargo builds the binary used by integration tests without cfg(test).
pub fn cli() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_meta-slide"));
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    command.env("META_SLIDE_ROOT", root);
    command
}
