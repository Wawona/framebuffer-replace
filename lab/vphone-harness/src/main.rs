//! Drives an already-running vphone guest through the existing sock client.
//! Does not boot a second hypervisor and does not publish artifacts.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn sock_py() -> PathBuf {
    if let Some(p) = env::var_os("FB_VPHONE_SOCK") {
        return PathBuf::from(p);
    }
    let mut dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    for _ in 0..6 {
        let candidate = dir.join("wwn-vphone/scripts/vphone-sock.py");
        if candidate.is_file() {
            return candidate;
        }
        if !dir.pop() {
            break;
        }
    }
    PathBuf::from("wwn-vphone/scripts/vphone-sock.py")
}

fn vphone_cli() -> Option<PathBuf> {
    if let Some(p) = env::var_os("FB_VPHONE_CLI") {
        return Some(PathBuf::from(p));
    }
    let home = env::var_os("HOME")?;
    let root = env::var_os("VPHONE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(home).join(".vphone"));
    let bundles = root.join("bundles");
    let rd = fs::read_dir(bundles).ok()?;
    for ent in rd.flatten() {
        let cli = ent
            .path()
            .join("VPhone.bundle/Contents/MacOS/vphone-cli");
        if cli.is_file() {
            return Some(cli);
        }
    }
    None
}

fn run(cmd: &mut Command) -> i32 {
    cmd.status().map(|s| s.code().unwrap_or(1)).unwrap_or(127)
}

fn main() {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "guest".into());
    let py = sock_py();
    match cmd.as_str() {
        "guest" => {
            if let Some(cli) = vphone_cli() {
                let _ = Command::new(&cli).args(["vm", "info", "wawona-jb"]).status();
            }
            std::process::exit(run(Command::new("python3").arg(&py).arg("ping")));
        }
        "install" => {
            let tipa = args.next().expect("tipa path");
            let remote = "/private/var/tmp/FramebufferProbe.tipa";
            let w = run(Command::new("python3")
                .arg(&py)
                .args(["--timeout", "120", "write", remote, &tipa]));
            if w != 0 {
                std::process::exit(w);
            }
            std::process::exit(run(Command::new("python3").arg(&py).args([
                "--timeout",
                "120",
                "rpc",
                "apps.install",
                &format!(r#"{{"path":"{remote}"}}"#),
            ])));
        }
        "launch" => {
            let id = args
                .next()
                .unwrap_or_else(|| "com.aspauldingcode.framebuffer-replace.lab".into());
            std::process::exit(run(Command::new("python3").arg(&py).args(["launch", &id])));
        }
        "artifact" => {
            let path = args.next().expect("artifact path");
            let meta = fs::metadata(&path).expect("artifact metadata");
            println!("bytes {}", meta.len());
            println!("method not_inferred_from_extension");
            std::process::exit(run(Command::new("shasum").args(["-a", "256", &path])));
        }
        "snapshots" => {
            let cli = vphone_cli().expect("vphone-cli");
            std::process::exit(run(Command::new(cli).args([
                "vm", "snapshot", "list", "wawona-jb",
            ])));
        }
        "shot" => {
            let path = args.next().expect("png path");
            std::process::exit(run(Command::new("python3").arg(&py).args([
                "--timeout",
                "40",
                "screenshot",
                &path,
            ])));
        }
        _ => {
            eprintln!("usage: fb-vphone <guest|artifact <file>|snapshots|install <tipa>|launch [bundle]|shot <png>>");
            std::process::exit(2);
        }
    }
}
