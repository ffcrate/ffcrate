use ffcrate_build_properties::{BuildProperties, Capability, Host, requirements};

fn main() -> Result<(), &'static str> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if let [command, platform, capabilities @ ..] = arguments.as_slice() {
        if command != "requirements" {
            return Err("unknown build-properties command");
        }
        let host = match platform.as_str() {
            "ios" => Host::Ios,
            "macos" => Host::Macos,
            "android" => Host::Android,
            _ => return Err("expected ios, macos or android"),
        };
        let capabilities = capabilities
            .iter()
            .map(|value| value.parse::<Capability>())
            .collect::<Result<Vec<_>, _>>()?;
        for item in requirements(host, &capabilities) {
            let (kind, key) = item.fields();
            println!("{kind} {key}");
        }
        return Ok(());
    }
    if !arguments.is_empty() {
        return Err("missing platform for build-properties command");
    }
    let properties = BuildProperties::from_env()?;
    println!(
        "{} {} {} {}",
        properties.ios_minimum,
        properties.android_minimum,
        properties.android_target,
        properties.android_compile
    );
    Ok(())
}
