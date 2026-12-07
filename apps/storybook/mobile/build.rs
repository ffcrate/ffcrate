use std::{env, path::PathBuf};

fn main() {
    let target = env::var("TARGET").expect("Cargo target");
    if target != "aarch64-apple-ios-sim" && target != "x86_64-apple-ios" {
        return;
    }
    // CoreSimulator reads the simulated application identity from this Mach-O section.
    let root =
        PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Storybook package directory"));
    let entitlements = root.join("ios/Simulator.entitlements");
    println!("cargo:rerun-if-changed={}", entitlements.display());
    for argument in [
        "-sectcreate",
        "__TEXT",
        "__entitlements",
        entitlements.to_str().expect("simulator entitlement path"),
    ] {
        println!("cargo:rustc-link-arg-bin=ffcrate-mobile-storybook=-Xlinker");
        println!("cargo:rustc-link-arg-bin=ffcrate-mobile-storybook={argument}");
    }
}
