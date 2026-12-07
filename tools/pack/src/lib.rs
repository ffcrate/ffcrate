use ffcrate::ota::{Config, Updater, Version};
use std::{fs::File, io::Read, path::Path};

pub mod localization;

#[cfg(any(test, windows))]
mod receipt;

#[cfg(windows)]
#[doc(hidden)]
pub mod windows_install;

const LICENSE_LIMIT: usize = 128 * 1024;
const LICENSE_SEPARATOR: &str = "\nlicense=\n";

pub fn read_license(path: &Path) -> Result<String, String> {
    let file = File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    file.take((LICENSE_LIMIT + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    license_text(&bytes)
}

fn license_text(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() > LICENSE_LIMIT {
        return Err("license exceeds 128 KiB".into());
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "license must be UTF-8 text")?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty()
        || text
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
    {
        return Err("license must contain readable text".into());
    }
    Ok(text.replace("\r\n", "\n").replace('\r', "\n"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    Online,
    Offline,
    OfflineExe,
}

impl Delivery {
    pub fn is_offline(self) -> bool {
        self != Self::Online
    }
}

#[derive(Clone, Debug)]
pub struct Manifest {
    pub name: String,
    pub application: String,
    pub channel: String,
    pub installed: Version,
    pub delivery: Delivery,
    pub webview2: bool,
    pub keys: Vec<String>,
    pub sources: Vec<String>,
    pub license: Option<String>,
    pub local: LocalLayout,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalLayout {
    pub executable: Option<String>,
    pub shortcut: Option<String>,
    pub uninstall_name: Option<String>,
}

fn windows_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 130
        && !value.starts_with(['.', ' '])
        && !value.ends_with(['.', ' '])
        && value
            .chars()
            .all(|ch| ch.is_alphanumeric() || matches!(ch, '.' | '-' | '_' | ' '))
}

impl Manifest {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > 64 * 1024 + LICENSE_SEPARATOR.len() + LICENSE_LIMIT {
            return Err("setup configuration exceeds size limit".into());
        }
        let input = std::str::from_utf8(bytes).map_err(|_| "invalid setup configuration")?;
        let (header, license) = match input.split_once(LICENSE_SEPARATOR) {
            Some((header, license)) => (header, Some(license_text(license.as_bytes())?)),
            None => (input, None),
        };
        if header.len() > 64 * 1024 {
            return Err("setup configuration exceeds size limit".into());
        }
        let mut values = header.lines();
        let mut field = |key: &str| {
            values
                .next()
                .and_then(|line| line.strip_prefix(key))
                .ok_or_else(|| format!("missing setup field {key}"))
        };
        let name = field("name=")?.to_owned();
        let application = field("app=")?.to_owned();
        let channel = field("channel=")?.to_owned();
        let installed = field("installed=")?.parse()?;
        let delivery = match field("mode=")? {
            "online" => Delivery::Online,
            "offline" => Delivery::Offline,
            "offline-exe" => Delivery::OfflineExe,
            _ => return Err("invalid installer mode".into()),
        };
        let mut keys = Vec::new();
        let mut sources = Vec::new();
        let mut webview2 = false;
        let mut local = LocalLayout::default();
        for value in values {
            if let Some(key) = value.strip_prefix("key=") {
                keys.push(key.to_owned());
            } else if let Some(source) = value.strip_prefix("source=") {
                sources.push(source.to_owned());
            } else if value == "webview2=evergreen" && !webview2 {
                webview2 = true;
            } else if let Some(path) = value.strip_prefix("program=")
                && local.executable.is_none()
            {
                local.executable = Some(path.to_owned());
            } else if let Some(path) = value.strip_prefix("start-menu=")
                && local.shortcut.is_none()
            {
                local.shortcut = Some(path.to_owned());
            } else if let Some(name) = value.strip_prefix("uninstall-name=")
                && local.uninstall_name.is_none()
            {
                local.uninstall_name = Some(name.to_owned());
            } else {
                return Err("invalid setup field".into());
            }
        }
        let manifest = Self {
            name,
            application,
            channel,
            installed,
            delivery,
            webview2,
            keys,
            sources,
            license,
            local,
        };
        manifest.config()?;
        Ok(manifest)
    }

    pub fn encode(&self) -> String {
        use std::fmt::Write;
        let mode = match self.delivery {
            Delivery::Online => "online",
            Delivery::Offline => "offline",
            Delivery::OfflineExe => "offline-exe",
        };
        let mut output = format!(
            "name={}\napp={}\nchannel={}\ninstalled={}\nmode={mode}\n",
            self.name, self.application, self.channel, self.installed
        );
        if self.webview2 {
            output.push_str("webview2=evergreen\n");
        }
        for (field, value) in [
            ("program", &self.local.executable),
            ("start-menu", &self.local.shortcut),
            ("uninstall-name", &self.local.uninstall_name),
        ] {
            if let Some(value) = value {
                writeln!(output, "{field}={value}").unwrap();
            }
        }
        for key in &self.keys {
            writeln!(output, "key={key}").unwrap();
        }
        for source in &self.sources {
            writeln!(output, "source={source}").unwrap();
        }
        if let Some(license) = &self.license {
            output.push_str(&LICENSE_SEPARATOR[1..]);
            output.push_str(license);
        }
        output
    }

    pub fn config(&self) -> Result<Config, String> {
        if self.name.is_empty() || self.name.chars().any(char::is_control) {
            return Err("installer needs a readable name".into());
        }
        if self.delivery != Delivery::OfflineExe && self.keys.is_empty() {
            return Err("installer needs a name and at least one public key".into());
        }
        for id in [&self.application, &self.channel] {
            if id.is_empty()
                || id.len() > 160
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            {
                return Err("invalid application or channel identifier".into());
            }
        }
        if self.delivery == Delivery::OfflineExe {
            if !self.keys.is_empty() || !self.sources.is_empty() {
                return Err("an offline executable installer has no update sources or keys".into());
            }
            if !self.application.contains('.')
                || !self.application.split('.').all(|segment| {
                    segment
                        .as_bytes()
                        .first()
                        .is_some_and(u8::is_ascii_alphanumeric)
                })
            {
                return Err(
                    "the local installation needs a qualified application identifier".into(),
                );
            }
            if self.local.executable.as_deref().is_some_and(|program| {
                !windows_name(program)
                    || !program.to_ascii_lowercase().ends_with(".exe")
                    || program.eq_ignore_ascii_case("uninstall.exe")
            }) || self.local.shortcut.as_deref().is_some_and(|shortcut| {
                shortcut.split('/').count() > 2 || !shortcut.split('/').all(windows_name)
            }) || self
                .local
                .uninstall_name
                .as_deref()
                .is_some_and(|name| !windows_name(name))
            {
                return Err("invalid Windows program, shortcut or uninstall name".into());
            }
        } else if self.local != LocalLayout::default() {
            return Err(
                "Windows executable layout is only supported by the local installer".into(),
            );
        }
        let mut config = Config::new(&self.application, &self.channel, self.installed);
        for key in &self.keys {
            config = config.public_key(key)?;
        }
        if self.delivery == Delivery::Online {
            for source in &self.sources {
                config = config.source(source);
            }
            Updater::new(config.clone())?;
        }
        Ok(config)
    }
}

/// Check the PE file type before embedding or installing local files.
pub fn require_windows_x64(bytes: &[u8], dll: bool) -> Result<(), String> {
    let offset = bytes
        .get(60..64)
        .and_then(|bytes| bytes.try_into().ok())
        .map(u32::from_le_bytes)
        .unwrap_or(0) as usize;
    let header = bytes
        .get(offset..offset.saturating_add(26))
        .unwrap_or_default();
    if bytes.starts_with(b"MZ")
        && header.starts_with(b"PE\0\0\x64\x86")
        && header.get(24..26) == Some(b"\x0b\x02")
        && (header[23] & 0x20 != 0) == dll
    {
        Ok(())
    } else {
        Err("the local package must contain a Windows x64 PE file of the expected type".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licensed_and_existing_manifests_round_trip() {
        let mut manifest = Manifest {
            name: "Example".into(),
            application: "test.example".into(),
            channel: "stable".into(),
            installed: Version(0, 0, 0, 0),
            delivery: Delivery::Offline,
            webview2: false,
            keys: vec![
                include_str!("../../../assets/test/ota/public.hex")
                    .trim()
                    .into(),
            ],
            sources: Vec::new(),
            license: None,
            local: LocalLayout::default(),
        };
        let existing = Manifest::decode(manifest.encode().as_bytes()).unwrap();
        assert!(existing.license.is_none());
        assert!(!existing.webview2);
        let text =
            license_text("\u{feff}Лицензия\r\n\r\nlicense=\nПоследняя строка".as_bytes()).unwrap();
        manifest.license = Some(text.clone());
        manifest.webview2 = true;
        let decoded = Manifest::decode(manifest.encode().as_bytes()).unwrap();
        assert!(decoded.webview2);
        assert_eq!(decoded.license.as_deref(), Some(text.as_str()));
        assert_eq!(text, "Лицензия\n\nlicense=\nПоследняя строка");
    }

    #[test]
    fn local_mode_does_not_weaken_signed_offline_requirements() {
        let input = "name=Example\napp=test.example\nchannel=stable\ninstalled=1.2.3.0\n";
        assert!(Manifest::decode(format!("{input}mode=offline\n").as_bytes()).is_err());
        let manifest = Manifest::decode(format!("{input}mode=offline-exe\n").as_bytes()).unwrap();
        assert!(manifest.delivery.is_offline());
        assert!(manifest.encode().contains("mode=offline-exe\n"));
        assert!(
            Manifest::decode(
                format!("{input}mode=offline-exe\nsource=https://example.com\n").as_bytes()
            )
            .is_err()
        );
    }
}
