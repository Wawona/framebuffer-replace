fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("apple-darwin") {
        return;
    }
    let mut build = cc::Build::new();
    build
        .file("native/fb_metal.m")
        .file("native/fb_bounce.m")
        .file("native/fb_pool.m")
        .flag("-fobjc-arc");
    if let Ok(sdk) = std::process::Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
    {
        if sdk.status.success() {
            let path = String::from_utf8_lossy(&sdk.stdout).trim().to_string();
            if !path.is_empty() {
                build.flag("-isysroot").flag(&path);
            }
        }
    }
    build.compile("fb_metal");
    println!("cargo:rustc-link-lib=framework=IOSurface");
    println!("cargo:rustc-link-lib=framework=Metal");
    println!("cargo:rustc-link-lib=framework=CoreFoundation");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=CoreGraphics");
    println!("cargo:rerun-if-changed=native/fb_metal.m");
    println!("cargo:rerun-if-changed=native/fb_bounce.m");
    println!("cargo:rerun-if-changed=native/fb_pool.m");
    println!("cargo:rerun-if-changed=native/fb_checked_surface.h");
}
