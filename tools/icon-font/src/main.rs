use ffcrate_icon_font::{Options, compile};
use std::{env, path::PathBuf, process::ExitCode};

const HELP: &str = "Usage: ffcrate-icon --family NAME --enum TYPE --out FILE.ttf [--base FILE.ttf] [--bindings FILE.rs] [--preview-dir DIR] [--inkscape PATH] SVG_OR_BITMAP ...";

fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let mut family = "FFCrate Icons".to_owned();
    let mut enum_name = "AppIcon".to_owned();
    let (mut out, mut base, mut bindings, mut preview) = (None, None, None, None);
    let mut inkscape = env::var_os("FFCRATE_INKSCAPE").map(PathBuf::from);
    let mut files = Vec::new();
    while let Some(arg) = args.next() {
        let get = || format!("missing value for {}", arg.to_string_lossy());
        match arg.to_str() {
            Some("--help" | "-h") => {
                println!("{HELP}");
                return Ok(());
            }
            Some("--family") => {
                family = args
                    .next()
                    .ok_or_else(get)?
                    .into_string()
                    .map_err(|_| "invalid family name")?
            }
            Some("--enum") => {
                enum_name = args
                    .next()
                    .ok_or_else(get)?
                    .into_string()
                    .map_err(|_| "invalid enum name")?
            }
            Some("--out") => out = Some(PathBuf::from(args.next().ok_or_else(get)?)),
            Some("--bindings") => bindings = Some(PathBuf::from(args.next().ok_or_else(get)?)),
            Some("--base") => base = Some(PathBuf::from(args.next().ok_or_else(get)?)),
            Some("--preview-dir") => preview = Some(PathBuf::from(args.next().ok_or_else(get)?)),
            Some("--inkscape") => inkscape = Some(PathBuf::from(args.next().ok_or_else(get)?)),
            Some("--") => {
                files.extend(args.map(PathBuf::from));
                break;
            }
            Some(option) if option.starts_with('-') => {
                return Err(format!("unknown option {option}"));
            }
            _ => files.push(arg.into()),
        }
    }
    let out = out.ok_or("set the --out TTF path")?;
    let bindings = bindings.unwrap_or_else(|| out.with_extension("rs"));
    let pack = compile(
        &files,
        &Options {
            family: &family,
            enum_name: &enum_name,
            base: base.as_deref(),
            inkscape: inkscape.as_deref(),
        },
    )?;
    pack.write(&out, &bindings)?;
    if let Some(preview) = preview {
        std::fs::create_dir_all(&preview).map_err(|e| e.to_string())?;
        for icon in &pack.icons {
            std::fs::write(
                preview.join(format!("{}.bmp", icon.name)),
                icon.original.preview_bmp(),
            )
            .map_err(|e| e.to_string())?;
        }
    }
    println!(
        "{} icons → {} and {}",
        pack.icons.len(),
        out.display(),
        bindings.display()
    );
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("ffcrate-icon: {error}\n{HELP}");
            ExitCode::FAILURE
        }
    }
}
