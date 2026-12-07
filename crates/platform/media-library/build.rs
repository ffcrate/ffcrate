use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/photos.m");
    let target = env::var("TARGET").unwrap();
    let arch = if target.starts_with("aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let (sdk, deployment) = match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "macos" => ("macosx", "-mmacosx-version-min=11.0"),
        "ios" if target.ends_with("-sim") || arch == "x86_64" => {
            ("iphonesimulator", "-mios-simulator-version-min=15.0")
        }
        "ios" => ("iphoneos", "-miphoneos-version-min=15.0"),
        _ => return,
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("ffcrate_photos.o");
    assert!(
        Command::new("xcrun")
            .args([
                "--sdk",
                sdk,
                "clang",
                "-arch",
                arch,
                deployment,
                "-fobjc-arc",
                "-c",
                "src/photos.m",
                "-o"
            ])
            .arg(&object)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new("xcrun")
            .args(["--sdk", sdk, "ar", "crs"])
            .arg(out.join("libffcrate_photos.a"))
            .arg(object)
            .status()
            .unwrap()
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ffcrate_photos");
    println!("cargo:rustc-link-lib=framework=Photos");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
