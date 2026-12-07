use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/raster.m");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let arch = if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let object = out.join("raster.o");
    let library = out.join("libffcrate_icon_raster.a");
    assert!(
        Command::new("xcrun")
            .args([
                "--sdk",
                "macosx",
                "clang",
                "-arch",
                arch,
                "-fobjc-arc",
                "-c",
                "src/raster.m",
                "-o"
            ])
            .arg(&object)
            .env_remove("IPHONEOS_DEPLOYMENT_TARGET")
            .status()
            .expect("Xcode command-line tools")
            .success()
    );
    assert!(
        Command::new("xcrun")
            .args(["--sdk", "macosx", "ar", "crs"])
            .arg(library)
            .arg(object)
            .status()
            .expect("archiver")
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ffcrate_icon_raster");
    println!("cargo:rustc-link-lib=framework=AppKit");
    println!("cargo:rustc-link-lib=framework=CoreGraphics");
}
