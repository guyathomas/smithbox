//! Package already-built binaries without running them.
use sb_contract::{AppError, Result};
use sb_release::{catalog::platform, pack::Package};
use std::{
    env,
    path::{Path, PathBuf},
    process::ExitCode,
};

fn run() -> Result<PathBuf> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if !(3..=4).contains(&args.len()) {
        return Err(AppError::invalid(
            "Usage: smithbox-package <binary-directory> <vgmstream-r2168.zip or macOS vgmstream-cli> <output-directory> [os-architecture]",
        ));
    }
    let checkout = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let native = platform();
    Package {
        checkout: &checkout,
        binaries: Path::new(&args[0]),
        decoder: Path::new(&args[1]),
        platform: args.get(3).and_then(|value| value.to_str()).unwrap_or(&native),
    }
    .publish(Path::new(&args[2]))
}

fn main() -> ExitCode {
    match run() {
        Ok(path) => {
            println!("{}", path.display());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{}", error.message);
            if let Some(details) = error.details {
                eprintln!("{details}")
            }
            ExitCode::FAILURE
        }
    }
}
