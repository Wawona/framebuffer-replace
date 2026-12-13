use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(path) = env::args().nth(1) else {
        eprintln!("usage: fb-manifest <RELEASE-MANIFEST.json>");
        return ExitCode::from(2);
    };
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    match fb_manifest::validate(&raw) {
        Ok(_) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("manifest rejected: {e:?}");
            ExitCode::from(1)
        }
    }
}
