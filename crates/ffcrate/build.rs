use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

fn native(file: &str) -> PathBuf {
    Path::new("crates/ffcrate/native").join(file)
}

fn main() {
    for file in [
        "apple/macos.m",
        "apple/mobile_ios.m",
        "apple/apple_notifications.m",
        "apple/system_apple.m",
        "apple/background_transfer_apple.h",
        "apple/background_upload_apple.h",
        "apple/speech_apple.h",
        "apple/live_transcription_apple.h",
        "apple/websocket_apple.h",
        "apple/calls_apple.h",
        "apple/application_apple.h",
        "apple/diagnostics_apple.h",
        "apple/clipboard_apple.h",
        "apple/inbound_apple.h",
        "apple/widget_apple.h",
        "apple/system_media.h",
        "apple/media_stream_apple.h",
        "apple/camera_apple.h",
        "apple/media_session_apple.h",
        "apple/gl_apple.h",
        "apple/platform_apple.h",
        "apple/accessibility_apple.h",
        "apple/age_range.swift",
        "apple/ota.m",
        "apple/gradient_apple.h",
        "apple/image_lru.h",
        "apple/raster_apple.h",
        "apple/webview_apple.h",
        "android/mobile_android.c",
        "include/mobile_host.h",
        "include/accessibility.h",
        "include/viewport.h",
    ] {
        println!("cargo:rerun-if-changed={}", native(file).display());
    }
    if env::var_os("CARGO_FEATURE_DESKTOP").is_none() {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if matches!(
        env::var("CARGO_CFG_TARGET_OS").as_deref(),
        Ok("ios" | "macos")
    ) {
        println!("cargo:rustc-link-lib=framework=MetricKit");
    }
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("ios") => return ios(&out),
        Ok("android") => return android(&out),
        Ok("macos") => {}
        Ok("windows") if env::var_os("CARGO_FEATURE_WEBVIEW2").is_some() => {
            return windows_webview2(&out);
        }
        _ => return,
    }
    let architecture = match env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x86_64",
        other => panic!("unsupported macOS architecture: {other}"),
    };
    let library = out.join("libffcrate_macos.a");
    if env::var_os("CARGO_FEATURE_WEBVIEW").is_some() {
        println!("cargo:rustc-link-lib=framework=WebKit");
    }
    let mut sources = vec![
        ("apple/macos.m", "ffcrate_macos.o"),
        ("apple/apple_notifications.m", "ffcrate_notifications.o"),
        ("apple/system_apple.m", "ffcrate_system.o"),
    ];
    if env::var_os("CARGO_FEATURE_OTA").is_some() {
        sources.push(("apple/ota.m", "ffcrate_ota.o"));
        println!("cargo:rustc-link-lib=framework=Security");
    }
    let mut archive = Command::new("xcrun");
    archive.args(["--sdk", "macosx", "ar", "crs"]).arg(&library);
    for (source, object) in sources {
        let object = out.join(object);
        let status = Command::new("xcrun")
            .args([
                "--sdk",
                "macosx",
                "clang",
                "-arch",
                architecture,
                "-fobjc-arc",
                "-Werror=return-type",
                "-c",
            ])
            .args(webview_define())
            .args(live_transcription_defines())
            .arg("-I")
            .arg(native("include"))
            .arg(native(source))
            .arg("-o")
            .arg(&object)
            .status()
            .expect("Xcode command-line tools are required for the AppKit backend");
        assert!(status.success(), "failed to compile {source}");
        archive.arg(object);
    }
    let status = archive.status().expect("Xcode archiver is required");
    assert!(status.success(), "failed to archive the AppKit backend");
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ffcrate_macos");
    for name in [
        "AppKit",
        "CoreText",
        "CoreGraphics",
        "QuartzCore",
        "UniformTypeIdentifiers",
        "UserNotifications",
        "AVFoundation",
        "AVKit",
        "MediaPlayer",
        "OpenGL",
        "CoreMedia",
        "CoreImage",
        "CoreVideo",
        "AudioToolbox",
        "CoreLocation",
        "ImageIO",
        "IOKit",
        "Photos",
        "PhotosUI",
        "Network",
        "PDFKit",
        "Speech",
        "AuthenticationServices",
        "Contacts",
        "UniformTypeIdentifiers",
        "EventKit",
        "StoreKit",
    ] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
}

fn windows_webview2(out: &Path) {
    println!("cargo:rerun-if-env-changed=FFCRATE_WEBVIEW2_SDK");
    let sdk = env::var_os("FFCRATE_WEBVIEW2_SDK")
        .map(PathBuf::from)
        .expect("set FFCRATE_WEBVIEW2_SDK to the extracted Microsoft.Web.WebView2 SDK");
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        Ok("x86_64") => "x64",
        Ok("aarch64") => "arm64",
        _ => panic!("unsupported WebView2 target architecture"),
    };
    let native = sdk.join("build/native").join(arch);
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let loader = native.join("WebView2LoaderStatic.lib");
        assert!(
            loader.is_file(),
            "WebView2 SDK loader missing at {}",
            loader.display()
        );
        println!("cargo:rerun-if-changed={}", loader.display());
        println!("cargo:rustc-link-search=native={}", native.display());
        println!("cargo:rustc-link-lib=static=WebView2LoaderStatic");
        for library in [
            "advapi32", "ole32", "oleaut32", "shlwapi", "user32", "uuid", "version",
        ] {
            println!("cargo:rustc-link-lib={library}");
        }
    } else {
        // The SDK's static loader uses the MSVC CRT. The GNU/LLVM toolchain uses
        // the same official loader DLL provided by the SDK, with a Win32 ABI.
        let loader = native.join("WebView2Loader.dll");
        assert!(
            loader.is_file(),
            "WebView2 SDK loader missing at {}",
            loader.display()
        );
        println!("cargo:rerun-if-changed={}", loader.display());
        let profile = out
            .ancestors()
            .nth(3)
            .expect("Cargo target profile directory");
        let destination = profile.join("WebView2Loader.dll");
        if std::fs::read(&destination).ok() != std::fs::read(&loader).ok() {
            std::fs::copy(&loader, &destination).expect("stage the official WebView2 loader");
        }
    }
}

fn execute(command: &mut Command, context: &str) {
    let status = command
        .status()
        .unwrap_or_else(|error| panic!("{context}: {error}"));
    assert!(status.success(), "{context}: {status}");
}

fn webview_define() -> Option<&'static str> {
    env::var_os("CARGO_FEATURE_WEBVIEW").map(|_| "-DFFCRATE_WEBVIEW=1")
}

fn live_transcription_defines() -> impl Iterator<Item = &'static str> {
    let enabled = env::var_os("CARGO_FEATURE_LIVE_TRANSCRIPTION").is_some();
    [
        enabled.then_some("-DFFCRATE_LIVE_TRANSCRIPTION=1"),
        (enabled && env::var("PROFILE").as_deref() == Ok("debug"))
            .then_some("-DFFCRATE_TINYASR_DEMO=1"),
    ]
    .into_iter()
    .flatten()
}

fn ios(out: &Path) {
    println!("cargo:rustc-link-lib=framework=CallKit");
    println!("cargo:rustc-link-lib=framework=PushKit");
    let target = env::var("TARGET").unwrap();
    let simulator = target.ends_with("-sim") || target.starts_with("x86_64");
    println!("cargo:rerun-if-env-changed=FFCRATE_IOS_MINIMUM");
    let version = ffcrate_build_properties::BuildProperties::from_env()
        .expect("valid native build properties")
        .ios_minimum;
    let (sdk, deployment) = if simulator {
        (
            "iphonesimulator",
            format!("-mios-simulator-version-min={version}"),
        )
    } else {
        ("iphoneos", format!("-miphoneos-version-min={version}"))
    };
    let arch = if target.starts_with("aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    let object = out.join("ffcrate_mobile_ios.o");
    let notifications = out.join("ffcrate_notifications.o");
    let system = out.join("ffcrate_system.o");
    let library = out.join("libffcrate_mobile.a");
    if webview_define().is_some() {
        println!("cargo:rustc-link-lib=framework=WebKit");
    }
    execute(
        Command::new("xcrun")
            .args([
                "--sdk",
                sdk,
                "clang",
                "-arch",
                arch,
                &deployment,
                "-fobjc-arc",
                "-Werror=return-type",
                "-c",
            ])
            .args(webview_define())
            .arg("-I")
            .arg(native("include"))
            .arg(native("apple/mobile_ios.m"))
            .arg("-o")
            .arg(&object),
        "compile UIKit host",
    );
    execute(
        Command::new("xcrun")
            .args([
                "--sdk",
                sdk,
                "clang",
                "-arch",
                arch,
                &deployment,
                "-fobjc-arc",
                "-Werror=return-type",
                "-c",
            ])
            .arg(native("apple/apple_notifications.m"))
            .arg("-o")
            .arg(&notifications),
        "compile Apple notification center",
    );
    let age = env::var_os("CARGO_FEATURE_APPLE_AGE_RANGE").is_some();
    execute(
        Command::new("xcrun")
            .args([
                "--sdk",
                sdk,
                "clang",
                "-arch",
                arch,
                &deployment,
                "-fobjc-arc",
                "-Werror=return-type",
                "-c",
            ])
            .args(age.then_some("-DFFCRATE_AGE_RANGE=1"))
            .args(live_transcription_defines())
            .arg("-I")
            .arg(native("include"))
            .arg(native("apple/system_apple.m"))
            .arg("-o")
            .arg(&system),
        "compile Apple mobile services",
    );
    execute(
        Command::new("xcrun")
            .args(["--sdk", sdk, "ar", "crs"])
            .arg(&library)
            .arg(&object)
            .arg(&notifications)
            .arg(&system),
        "archive UIKit host",
    );
    if age {
        let object = out.join("ffcrate_age_range.o");
        let swift_target = format!(
            "{arch}-apple-ios{version}{}",
            if simulator { "-simulator" } else { "" }
        );
        let sdk_path = Command::new("xcrun")
            .args(["--sdk", sdk, "--show-sdk-path"])
            .output()
            .expect("locate the iOS SDK");
        let sdk_path = String::from_utf8(sdk_path.stdout).expect("iOS SDK path");
        execute(
            Command::new("xcrun")
                .args([
                    "--sdk",
                    sdk,
                    "swiftc",
                    "-parse-as-library",
                    "-O",
                    "-target",
                    &swift_target,
                    "-sdk",
                    sdk_path.trim(),
                    "-emit-object",
                ])
                .arg("-module-cache-path")
                .arg(out.join("swift-modules"))
                .arg(native("apple/age_range.swift"))
                .arg("-o")
                .arg(&object),
            "compile Declared Age Range bridge",
        );
        execute(
            Command::new("xcrun")
                .args(["--sdk", sdk, "ar", "r"])
                .arg(&library)
                .arg(&object),
            "archive Declared Age Range bridge",
        );
        let swift = Command::new("xcrun")
            .args(["--sdk", sdk, "--find", "swiftc"])
            .output()
            .expect("locate the Swift toolchain");
        let swift = String::from_utf8(swift.stdout).expect("Swift compiler path");
        let libraries = Path::new(swift.trim())
            .parent()
            .and_then(Path::parent)
            .expect("Swift distribution")
            .join("lib/swift")
            .join(sdk);
        println!("cargo:rustc-link-search=native={}", libraries.display());
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,DeclaredAgeRange");
    }
    if env::var_os("CARGO_FEATURE_OTA").is_some() {
        let crypto = out.join("ffcrate_ios_ota.o");
        execute(
            Command::new("xcrun")
                .args([
                    "--sdk",
                    sdk,
                    "clang",
                    "-arch",
                    arch,
                    &deployment,
                    "-fobjc-arc",
                    "-c",
                ])
                .arg(native("apple/ota.m"))
                .arg("-o")
                .arg(&crypto),
            "compile Apple update verification",
        );
        execute(
            Command::new("xcrun")
                .args(["--sdk", sdk, "ar", "r"])
                .arg(&library)
                .arg(crypto),
            "archive Apple update verification",
        );
        println!("cargo:rustc-link-lib=framework=Security");
    }
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ffcrate_mobile");
    for name in [
        "UIKit",
        "Foundation",
        "CoreGraphics",
        "CoreText",
        "ImageIO",
        "QuartzCore",
        "UniformTypeIdentifiers",
        "PhotosUI",
        "UserNotifications",
        "BackgroundTasks",
        "ReplayKit",
        "VideoToolbox",
        "AVFoundation",
        "AVKit",
        "MediaPlayer",
        "OpenGLES",
        "GLKit",
        "CoreMedia",
        "CoreImage",
        "CoreVideo",
        "AudioToolbox",
        "CoreLocation",
        "CoreMotion",
        "Network",
        "AppTrackingTransparency",
        "Speech",
        "AuthenticationServices",
        "Contacts",
        "ContactsUI",
        "UniformTypeIdentifiers",
        "EventKit",
        "EventKitUI",
        "MessageUI",
        "StoreKit",
        "DeviceCheck",
        "CoreTelephony",
        "Photos",
    ] {
        println!("cargo:rustc-link-lib=framework={name}");
    }
}

fn android(out: &Path) {
    println!("cargo:rerun-if-env-changed=FFCRATE_ANDROID_CC");
    let target = env::var("TARGET")
        .unwrap()
        .to_ascii_uppercase()
        .replace('-', "_");
    let linker = format!("CARGO_TARGET_{target}_LINKER");
    println!("cargo:rerun-if-env-changed={linker}");
    let compiler = PathBuf::from(
        env::var_os("FFCRATE_ANDROID_CC")
            .or_else(|| env::var_os(&linker))
            .or_else(|| env::var_os("RUSTC_LINKER"))
            .expect("set FFCRATE_ANDROID_CC to the NDK clang wrapper used by the target"),
    );
    let archive = compiler.with_file_name("llvm-ar");
    let object = out.join("ffcrate_mobile_android.o");
    let library = out.join("libffcrate_mobile.a");
    execute(
        Command::new(&compiler)
            .args(["-std=c17", "-fPIC", "-Werror=return-type", "-c"])
            .args(webview_define())
            .arg("-I")
            .arg(native("include"))
            .arg(native("android/mobile_android.c"))
            .arg("-o")
            .arg(&object),
        "compile Android JNI host",
    );
    execute(
        Command::new(archive).arg("crs").arg(&library).arg(&object),
        "archive Android JNI host",
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=ffcrate_mobile");
    println!("cargo:rustc-link-lib=jnigraphics");
    println!("cargo:rustc-link-lib=log");
}
