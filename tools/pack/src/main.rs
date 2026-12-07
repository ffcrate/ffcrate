use ffcrate::ota::Version;
use ffcrate_pack::{
    Delivery, LocalLayout, Manifest,
    localization::{Locale, Text, system_locale},
    read_license, require_windows_x64,
};
use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::{SystemTime, UNIX_EPOCH},
};

mod zip;

const USAGE: &str = "ffcrate-pack --app PATH --name NAME [--formats portable,online,offline,offline-exe] [--out DIR] [--lang TAG]\nWindows x64 offline-exe: --app-id NAME --installed VERSION [--webview2 --webview2-loader DLL [--webview2-standalone EXE]]";

fn help(locale: Locale) -> String {
    let options = [
        Text::HelpInstaller,
        Text::HelpDelivery,
        Text::HelpWebView2,
        Text::HelpBuild,
        Text::HelpSign,
    ];
    let languages = Locale::ALL
        .iter()
        .map(|locale| locale.tag())
        .collect::<Vec<_>>()
        .join(", ");
    let language_help = Text::HelpLanguage.render(locale, &[("languages", &languages)]);
    std::iter::once(USAGE)
        .chain(options.into_iter().map(|message| message.get(locale)))
        .chain(std::iter::once(language_help.as_str()))
        .collect::<Vec<_>>()
        .join("\n")
}

fn cli_locale(arguments: &[OsString], mut locale: Locale) -> Result<Locale, String> {
    let mut arguments = arguments.iter();
    while let Some(flag) = arguments.next() {
        if flag == "--help" || flag == "-h" || flag == "--webview2" {
            continue;
        }
        let value = arguments.next();
        if flag != "--lang" {
            continue;
        }
        let tag = value.ok_or_else(|| Text::MissingValue.render(locale, &[("flag", "--lang")]))?;
        let tag = tag.to_str().ok_or(Text::UnicodeValue.get(locale))?;
        locale = Locale::from_tag(tag)
            .ok_or_else(|| Text::UnsupportedLanguage.render(locale, &[("tag", tag)]))?;
    }
    Ok(locale)
}

struct Options {
    app: PathBuf,
    stem: String,
    name: String,
    formats: Vec<String>,
    out: PathBuf,
    target: Option<String>,
    application: String,
    channel: String,
    installed: Version,
    webview2: bool,
    webview2_loader: Option<PathBuf>,
    webview2_standalone: Option<PathBuf>,
    local: LocalLayout,
    keys: Vec<String>,
    sources: Vec<String>,
    package: Option<PathBuf>,
    index: Option<PathBuf>,
    license: Option<String>,
    mac_signer: Option<String>,
    notary: Option<String>,
    win_thumbprint: Option<String>,
    timestamp: Option<String>,
}

fn parse(arguments: Vec<OsString>, locale: Locale) -> Result<Option<Options>, String> {
    let mut args = arguments.into_iter();
    let mut app = None;
    let mut name = None;
    let mut formats = vec!["portable".into()];
    let mut out = PathBuf::from("target/packages");
    let mut target = None;
    let mut application = String::new();
    let mut channel = "stable".to_owned();
    let mut installed = Version(0, 0, 0, 0);
    let mut webview2 = false;
    let (mut webview2_loader, mut webview2_standalone) = (None, None);
    let mut local = LocalLayout::default();
    let (mut keys, mut sources) = (Vec::new(), Vec::new());
    let (mut package, mut index) = (None, None);
    let mut license = None;
    let (mut mac_signer, mut notary, mut win_thumbprint, mut timestamp) = (None, None, None, None);
    while let Some(flag) = args.next() {
        if flag == "--help" || flag == "-h" {
            println!("{}", help(locale));
            return Ok(None);
        }
        if flag == "--webview2" {
            webview2 = true;
            continue;
        }
        let value = args.next().ok_or_else(|| {
            Text::MissingValue.render(locale, &[("flag", &flag.to_string_lossy())])
        })?;
        let text = || {
            value
                .clone()
                .into_string()
                .map_err(|_| Text::UnicodeValue.get(locale))
        };
        match flag.to_str() {
            Some("--app") => app = Some(PathBuf::from(value)),
            Some("--name") => name = Some(text()?),
            Some("--formats") => {
                formats = text()?.split(',').map(str::to_owned).collect();
                for value in &formats {
                    if !matches!(
                        value.as_str(),
                        "portable" | "online" | "offline" | "offline-exe"
                    ) {
                        return Err(Text::UnknownFormat.render(locale, &[("value", value)]));
                    }
                }
                formats.sort();
                formats.dedup();
            }
            Some("--out") => out = value.into(),
            Some("--target") => target = Some(text()?),
            Some("--app-id") => application = text()?,
            Some("--channel") => channel = text()?,
            Some("--installed") => installed = text()?.parse()?,
            Some("--webview2-loader") => webview2_loader = Some(PathBuf::from(value)),
            Some("--webview2-standalone") => webview2_standalone = Some(PathBuf::from(value)),
            Some("--program-name") => local.executable = Some(text()?),
            Some("--start-menu") => local.shortcut = Some(text()?),
            Some("--uninstall-name") => local.uninstall_name = Some(text()?),
            Some("--public-key") => {
                keys.push(fs::read_to_string(value).map_err(io)?.trim().to_owned())
            }
            Some("--source") => sources.push(text()?),
            Some("--package") => package = Some(PathBuf::from(value)),
            Some("--index") => index = Some(PathBuf::from(value)),
            Some("--license") => license = Some(read_license(Path::new(&value))?),
            Some("--mac-app-signer") => mac_signer = Some(text()?),
            Some("--mac-notary-profile") => notary = Some(text()?),
            Some("--win-thumbprint") => win_thumbprint = Some(text()?),
            Some("--timestamp") => timestamp = Some(text()?),
            Some("--lang") => {}
            _ => {
                return Err(
                    Text::UnknownOption.render(locale, &[("flag", &flag.to_string_lossy())])
                );
            }
        }
    }
    let app = app
        .ok_or_else(|| Text::RequiredOption.render(locale, &[("flag", "--app")]))?
        .canonicalize()
        .map_err(io)?;
    let name = name.ok_or_else(|| Text::RequiredOption.render(locale, &[("flag", "--name")]))?;
    let stem = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_owned();
    if stem.is_empty() || name.chars().any(char::is_control) {
        return Err(Text::InvalidPackageName.get(locale).into());
    }
    Ok(Some(Options {
        app,
        stem,
        name,
        formats,
        out,
        target,
        application,
        channel,
        installed,
        webview2,
        webview2_loader,
        webview2_standalone,
        local,
        keys,
        sources,
        package,
        index,
        license,
        mac_signer,
        notary,
        win_thumbprint,
        timestamp,
    }))
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(parent: &Path) -> Result<Self, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io)?
            .as_nanos();
        let path = parent.join(format!(".ffcrate-pack-{}-{stamp}", std::process::id()));
        fs::create_dir(&path).map_err(io)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn local_webview2_feature(
    enabled: bool,
    loader: bool,
    standalone: bool,
) -> Result<Option<&'static str>, String> {
    match (enabled, loader, standalone) {
        (false, false, false) => Ok(None),
        (true, true, false) => Ok(Some("webview2-bootstrapper")),
        (true, true, true) => Ok(Some("webview2-runtime")),
        _ => Err("offline-exe WebView2 needs --webview2 and --webview2-loader together; --webview2-standalone is optional".into()),
    }
}

fn run(arguments: Vec<OsString>, locale: Locale) -> Result<(), String> {
    let Some(options) = parse(arguments, locale)? else {
        return Ok(());
    };
    fs::create_dir_all(&options.out).map_err(io)?;
    let output = options.out.canonicalize().map_err(io)?;
    let scratch = Scratch::new(&output)?;
    let windows = options
        .target
        .as_ref()
        .map_or(cfg!(target_os = "windows"), |target| {
            target.contains("-windows-")
        });
    if options.webview2 && !windows {
        return Err(Text::WebView2WindowsOnly.get(locale).into());
    }
    let local = options.formats.iter().any(|format| format == "offline-exe");
    if local {
        let windows_x64 = options.target.as_deref().map_or(
            cfg!(all(target_os = "windows", target_arch = "x86_64")),
            |target| target.starts_with("x86_64-pc-windows-"),
        );
        if !windows_x64 || !options.app.is_file() {
            return Err("offline-exe requires a Windows x64 target and an application EXE".into());
        }
        require_windows_x64(&fs::read(&options.app).map_err(io)?, false)?;
        if options.package.is_some() || options.index.is_some() {
            return Err(
                "offline-exe embeds the application directly and takes no signed package or index"
                    .into(),
            );
        }
        local_webview2_feature(
            options.webview2,
            options.webview2_loader.is_some(),
            options.webview2_standalone.is_some(),
        )?;
    } else if options.webview2_loader.is_some() || options.webview2_standalone.is_some() {
        return Err("explicit bundled WebView2 files are only supported by offline-exe".into());
    }
    if windows
        && options.app.is_dir()
        && output.starts_with(&options.app)
        && options.formats.iter().any(|format| format == "portable")
    {
        return Err(Text::OutsideDirectory.get(locale).into());
    }
    if let Some(target) = &options.target
        && !windows
        && !target.ends_with("-apple-darwin")
    {
        return Err(Text::TargetPlatform.get(locale).into());
    }
    if options.notary.is_some() && options.mac_signer.is_none() {
        return Err(Text::RequiresSigner.get(locale).into());
    }
    for format in &options.formats {
        let artifact = match format.as_str() {
            "portable" => portable(&options, &scratch.0, windows, locale)?,
            "online" => installer(&options, &scratch.0, windows, Delivery::Online, locale)?,
            "offline" => installer(&options, &scratch.0, windows, Delivery::Offline, locale)?,
            "offline-exe" => {
                installer(&options, &scratch.0, windows, Delivery::OfflineExe, locale)?
            }
            _ => unreachable!(),
        };
        let final_path = output.join(
            artifact
                .file_name()
                .ok_or(Text::InvalidArtifact.get(locale))?,
        );
        if final_path.symlink_metadata().is_ok() {
            return Err(
                Text::OutputExists.render(locale, &[("path", &final_path.to_string_lossy())])
            );
        }
        fs::rename(&artifact, &final_path).map_err(io)?;
        println!("{}", final_path.display());
    }
    Ok(())
}

fn portable(
    options: &Options,
    scratch: &Path,
    windows: bool,
    locale: Locale,
) -> Result<PathBuf, String> {
    let filename = scratch.join(format!("{}-portable.zip", options.stem));
    if windows {
        let gnu = options
            .target
            .as_deref()
            .map_or(cfg!(target_env = "gnu"), |target| {
                target.contains("-windows-gnu")
            });
        zip::portable(&options.app, &filename, options.webview2 && gnu).map_err(io)?;
    } else if options.app.extension().is_some_and(|ext| ext == "app") {
        ditto(&options.app, &filename, locale)?;
    } else {
        return Err(Text::MacAppRequired.get(locale).into());
    }
    Ok(filename)
}

fn ditto(from: &Path, to: &Path, locale: Locale) -> Result<(), String> {
    checked(
        Command::new("/usr/bin/ditto")
            .args(["-c", "-k", "--sequesterRsrc", "--keepParent"])
            .arg(from)
            .arg(to),
        locale,
    )
}

fn setup_build(root: &Path, build: &Path, target: Option<&str>, binary: &str) -> Command {
    let mut cargo = Command::new(env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo")));
    cargo
        .current_dir(root)
        .args([
            "build",
            "--release",
            "--locked",
            "--offline",
            "--no-default-features",
            "-p",
            "ffcrate-pack",
            "--bin",
            binary,
            "--target-dir",
        ])
        .arg(build);
    for variable in [
        "CONFIG",
        "INDEX",
        "PACKAGE",
        "LOADER",
        "RUNTIME",
        "UNINSTALLER",
    ] {
        cargo.env_remove(format!("FFCRATE_SETUP_{variable}"));
    }
    if let Some(target) = target {
        cargo.arg("--target").arg(target);
    }
    cargo
}

fn installer(
    options: &Options,
    scratch: &Path,
    windows: bool,
    delivery: Delivery,
    locale: Locale,
) -> Result<PathBuf, String> {
    let mode = match delivery {
        Delivery::Online => "online",
        Delivery::Offline => "offline",
        Delivery::OfflineExe => "offline-exe",
    };
    let manifest = Manifest {
        name: options.name.clone(),
        application: options.application.clone(),
        channel: options.channel.clone(),
        installed: options.installed,
        delivery,
        webview2: options.webview2,
        keys: options.keys.clone(),
        sources: options.sources.clone(),
        license: options.license.clone(),
        local: options.local.clone(),
    };
    manifest.config()?;
    let config = scratch.join(format!("setup-{mode}.conf"));
    fs::write(&config, manifest.encode()).map_err(io)?;
    let payload = if delivery == Delivery::Offline {
        let package = options
            .package
            .as_ref()
            .ok_or_else(|| Text::OfflineRequired.render(locale, &[("flag", "--package")]))?
            .canonicalize()
            .map_err(io)?;
        let index = options
            .index
            .as_ref()
            .ok_or_else(|| Text::OfflineRequired.render(locale, &[("flag", "--index")]))?
            .canonicalize()
            .map_err(io)?;
        let expected = if windows { "msix" } else { "pkg" };
        if !package.is_file()
            || package
                .extension()
                .is_none_or(|ext| !ext.eq_ignore_ascii_case(expected))
            || !index.is_file()
        {
            return Err(Text::OfflinePayload.render(locale, &[("ext", expected)]));
        }
        Some((package, index))
    } else {
        None
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap();
    let build = scratch.join("build-target");
    let profile = options
        .target
        .as_ref()
        .map_or_else(|| build.clone(), |target| build.join(target))
        .join("release");
    let mut cargo = setup_build(root, &build, options.target.as_deref(), "ffcrate-setup");
    if windows {
        let feature = if delivery == Delivery::OfflineExe {
            local_webview2_feature(
                options.webview2,
                options.webview2_loader.is_some(),
                options.webview2_standalone.is_some(),
            )?
        } else {
            options.webview2.then_some("webview2-bootstrapper")
        };
        if let Some(feature) = feature {
            cargo.args(["--features", feature]);
        }
        cargo.env("FFCRATE_SETUP_CONFIG", &config);
        if let Some((package, index)) = &payload {
            cargo
                .env("FFCRATE_SETUP_PACKAGE", package)
                .env("FFCRATE_SETUP_INDEX", index);
        }
        if delivery == Delivery::OfflineExe {
            let mut uninstall =
                setup_build(root, &build, options.target.as_deref(), "ffcrate-uninstall");
            uninstall.env("FFCRATE_SETUP_CONFIG", &config);
            checked(&mut uninstall, locale)?;
            cargo.env(
                "FFCRATE_SETUP_UNINSTALLER",
                profile.join("ffcrate-uninstall.exe"),
            );
            cargo.env("FFCRATE_SETUP_PACKAGE", &options.app);
            if let Some(loader) = &options.webview2_loader {
                let loader = loader.canonicalize().map_err(io)?;
                require_windows_x64(&fs::read(&loader).map_err(io)?, true)?;
                cargo.env("FFCRATE_SETUP_LOADER", loader);
            }
            if let Some(runtime) = &options.webview2_standalone {
                let runtime = runtime.canonicalize().map_err(io)?;
                if fs::metadata(&runtime).map_err(io)?.len() < 8 * 1024 * 1024 {
                    return Err(
                        "WebView2 offline payload must be the full Evergreen Standalone Installer"
                            .into(),
                    );
                }
                cargo.env("FFCRATE_SETUP_RUNTIME", runtime);
            }
        }
    }
    checked(&mut cargo, locale)?;
    if windows {
        let output = scratch.join(format!("{}-setup-{mode}.exe", options.stem));
        fs::copy(profile.join("ffcrate-setup.exe"), &output).map_err(io)?;
        if let Some(thumbprint) = &options.win_thumbprint {
            let timestamp = options
                .timestamp
                .as_ref()
                .filter(|url| url.starts_with("https://"))
                .ok_or(Text::WindowsTimestamp.get(locale))?;
            checked(
                Command::new("SignTool.exe")
                    .args([
                        "sign", "/sha1", thumbprint, "/fd", "SHA256", "/tr", timestamp, "/td",
                        "SHA256",
                    ])
                    .arg(&output),
                locale,
            )?;
            checked(
                Command::new("SignTool.exe")
                    .args(["verify", "/pa"])
                    .arg(&output),
                locale,
            )?;
        }
        return Ok(output);
    }
    let app = scratch.join(format!("{}-setup-{mode}.app", options.stem));
    let resources = app.join("Contents/Resources");
    let macos = app.join("Contents/MacOS");
    fs::create_dir_all(&resources).map_err(io)?;
    fs::create_dir_all(&macos).map_err(io)?;
    fs::copy(profile.join("ffcrate-setup"), macos.join("ffcrate-setup")).map_err(io)?;
    fs::copy(config, resources.join("setup.conf")).map_err(io)?;
    fs::copy(
        root.join("assets/brand/ffcrate.icns"),
        resources.join("FFCrate.icns"),
    )
    .map_err(io)?;
    if let Some((package, index)) = payload {
        fs::copy(package, resources.join("application.pkg")).map_err(io)?;
        fs::copy(index, resources.join("package.ffcrate")).map_err(io)?;
    }
    let name = xml(&options.name);
    let display_name = xml(&Text::SetupTitle.render(Locale::En, &[("name", &options.name)]));
    for &language in Locale::ALL {
        let directory = resources.join(format!("{}.lproj", language.tag()));
        fs::create_dir_all(&directory).map_err(io)?;
        let display_name = Text::SetupTitle.render(language, &[("name", &options.name)]);
        let display_name = display_name.replace('\\', "\\\\").replace('"', "\\\"");
        fs::write(
            directory.join("InfoPlist.strings"),
            format!(
                "CFBundleDisplayName = \"{display_name}\";\nCFBundleName = \"{display_name}\";\n"
            ),
        )
        .map_err(io)?;
    }
    let id = &options.application;
    fs::write(app.join("Contents/Info.plist"), format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>{name}</string>
<key>CFBundleDisplayName</key><string>{display_name}</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>CFBundleIdentifier</key><string>{id}.setup.{mode}</string>
<key>CFBundleExecutable</key><string>ffcrate-setup</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1.0.0</string>
<key>CFBundleShortVersionString</key><string>1.0.0</string>
<key>CFBundleIconFile</key><string>FFCrate.icns</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
"#)).map_err(io)?;
    if let Some(identity) = &options.mac_signer {
        checked(
            Command::new("/usr/bin/codesign")
                .args([
                    "--force",
                    "--options",
                    "runtime",
                    "--timestamp",
                    "--sign",
                    identity,
                ])
                .arg(&app),
            locale,
        )?;
        checked(
            Command::new("/usr/bin/codesign")
                .args(["--verify", "--strict"])
                .arg(&app),
            locale,
        )?;
    }
    if let Some(profile) = &options.notary {
        let zip = scratch.join(format!("notary-{mode}.zip"));
        ditto(&app, &zip, locale)?;
        checked(
            Command::new("xcrun")
                .args(["notarytool", "submit"])
                .arg(zip)
                .args(["--keychain-profile", profile, "--wait"]),
            locale,
        )?;
        checked(
            Command::new("xcrun").args(["stapler", "staple"]).arg(&app),
            locale,
        )?;
    }
    Ok(app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_webview2_prefers_the_bootstrapper_unless_a_standalone_installer_is_supplied() {
        assert_eq!(
            local_webview2_feature(true, true, false).unwrap(),
            Some("webview2-bootstrapper")
        );
        assert_eq!(
            local_webview2_feature(true, true, true).unwrap(),
            Some("webview2-runtime")
        );
        assert_eq!(local_webview2_feature(false, false, false).unwrap(), None);
        assert!(local_webview2_feature(true, false, false).is_err());
        assert!(local_webview2_feature(true, false, true).is_err());
        assert!(local_webview2_feature(false, true, false).is_err());
        assert!(local_webview2_feature(false, false, true).is_err());
    }
}

fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn io(error: impl std::fmt::Display) -> String {
    error.to_string()
}
fn checked(command: &mut Command, locale: Locale) -> Result<(), String> {
    let status = command.status().map_err(io)?;
    if status.success() {
        Ok(())
    } else {
        Err(Text::CommandFailed.render(
            locale,
            &[
                ("program", &command.get_program().to_string_lossy()),
                ("status", &status.to_string()),
            ],
        ))
    }
}

fn main() -> ExitCode {
    let arguments = env::args_os().skip(1).collect::<Vec<_>>();
    let system = system_locale();
    let locale = match cli_locale(&arguments, system) {
        Ok(locale) => locale,
        Err(error) => {
            eprintln!("{error}\n{}", help(system));
            return ExitCode::FAILURE;
        }
    };
    match run(arguments, locale) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}\n{error}\n{}",
                Text::PackFailed.get(locale),
                help(locale)
            );
            ExitCode::FAILURE
        }
    }
}
