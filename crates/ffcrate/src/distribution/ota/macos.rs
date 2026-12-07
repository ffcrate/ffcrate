use std::{path::Path, process::Command};

pub(crate) fn check_installer(path: &Path) -> Result<(), String> {
    for (tool, arguments) in [
        ("/usr/sbin/pkgutil", &["--check-signature"][..]),
        ("/usr/sbin/spctl", &["--assess", "--type", "install"][..]),
    ] {
        let result = Command::new(tool)
            .args(arguments)
            .arg(path)
            .output()
            .map_err(super::super::io_error)?;
        if !result.status.success() {
            let reason = if result.stderr.is_empty() {
                &result.stdout
            } else {
                &result.stderr
            };
            return Err(format!(
                "macOS refused the installer package: {}",
                String::from_utf8_lossy(reason).trim()
            ));
        }
    }
    Ok(())
}

const AUTHORIZE: &str = r#"
use scripting additions

on run argv
    set commandLine to "/bin/sh -c " & (quoted form of (item 1 of argv)) & " ffcrate-installer"
    repeat with parameter in (items 2 thru 5 of argv)
        set commandLine to commandLine & " " & (quoted form of (contents of parameter))
    end repeat
    do shell script commandLine with administrator privileges
end run
"#;

// A user-owned staging path may change during authorization. Install only the copy whose
// length, signed-index digest and macOS trust are checked in a root-owned private directory.
const APPLY_PACKAGE: &str = r#"
set -eu
umask 077
directory=$(/usr/bin/mktemp -d /private/var/tmp/ffcrate-install.XXXXXXXX)
package="$directory/application.pkg"
trap '/bin/rm -f "$package"; /bin/rmdir "$directory"' EXIT
/usr/bin/head -c "$2" "$1" > "$package"
if [ "$(/usr/bin/stat -f %z "$package")" != "$3" ]; then
    echo 'Package size changed during authorization.' >&2
    exit 1
fi
digest=$(/usr/bin/shasum -a 256 "$package")
if [ "${digest%% *}" != "$4" ]; then
    echo 'Package checksum changed during authorization.' >&2
    exit 1
fi
/usr/sbin/pkgutil --check-signature "$package" >/dev/null
/usr/sbin/spctl --assess --type install "$package"
if ! /usr/sbin/installer -pkg "$package" -target / -verboseR >&2; then
    exit 1
fi
"#;

pub(crate) fn install(
    path: &Path,
    release: &super::super::Release,
    _: bool,
    _: Option<&str>,
) -> Result<(), String> {
    use std::fmt::Write;
    let mut digest = String::with_capacity(64);
    for byte in release.digest {
        let _ = write!(digest, "{byte:02x}");
    }
    let result = Command::new("/usr/bin/osascript")
        .args(["-e", AUTHORIZE, APPLY_PACKAGE])
        .arg(path)
        .arg((release.length + 1).to_string())
        .arg(release.length.to_string())
        .arg(digest)
        .output()
        .map_err(super::super::io_error)?;
    if result.status.success() {
        return Ok(());
    }
    let reason = String::from_utf8_lossy(&result.stderr);
    if reason.trim_end().ends_with("(-128)") {
        return Err("Installation authorization was cancelled.".into());
    }
    Err(format!("macOS installation failed. {}", reason.trim()))
}
