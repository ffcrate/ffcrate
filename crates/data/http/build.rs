use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/apple.m");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let target = env::var("TARGET").unwrap();
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        _ => "x86_64",
    };
    let (sdk, deployment) = match os.as_str() {
        "macos" => ("macosx", "-mmacosx-version-min=11.0"),
        "ios" if target.ends_with("-sim") || arch == "x86_64" => {
            ("iphonesimulator", "-mios-simulator-version-min=15.0")
        }
        "ios" => ("iphoneos", "-miphoneos-version-min=15.0"),
        _ => return,
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("ffcrate_http.o");
    let library = out.join("libffcrate_http_apple.a");
    let compiled = Command::new("xcrun")
        .args([
            "--sdk",
            sdk,
            "clang",
            "-arch",
            arch,
            deployment,
            "-fobjc-arc",
            "-c",
            "src/apple.m",
            "-o",
        ])
        .arg(&object)
        .status()
        .expect("Xcode tools");
    assert!(compiled.success(), "compile platform HTTPS transport");
    let archived = Command::new("xcrun")
        .args(["--sdk", sdk, "ar", "crs"])
        .arg(library)
        .arg(object)
        .status()
        .expect("Xcode tools");
    assert!(archived.success(), "archive platform HTTPS transport");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ffcrate_http_apple");
    println!("cargo:rustc-link-lib=framework=Foundation");
}
