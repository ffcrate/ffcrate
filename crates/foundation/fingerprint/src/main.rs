use ffcrate_fingerprint::Inputs;
use std::{env, io, path::PathBuf};

const USAGE: &str = "Usage: ffcrate-fingerprint ROOT [--input RELATIVE] [--ignore RELATIVE] [--setting KEY=VALUE] [--manifest]";

fn main() -> Result<(), String> {
    let mut arguments = env::args_os().skip(1);
    let root = PathBuf::from(arguments.next().ok_or(USAGE)?);
    if root == PathBuf::from("--help") {
        println!("{USAGE}");
        return Ok(());
    }
    let mut inputs = Inputs::default();
    let mut list = false;
    while let Some(option) = arguments.next() {
        match option.to_str() {
            Some("--input") => {
                inputs = inputs.include(PathBuf::from(arguments.next().ok_or(USAGE)?))
            }
            Some("--ignore") => {
                inputs = inputs.ignore(PathBuf::from(arguments.next().ok_or(USAGE)?))
            }
            Some("--setting") => {
                let argument = arguments
                    .next()
                    .and_then(|value| value.into_string().ok())
                    .ok_or(USAGE)?;
                let (name, value) = argument.split_once('=').ok_or(USAGE)?;
                inputs = inputs.setting(name, value);
            }
            Some("--manifest") => list = true,
            _ => return Err(USAGE.into()),
        }
    }
    let manifest = inputs
        .collect(root)
        .map_err(|error: io::Error| error.to_string())?;
    println!("{}", manifest.digest);
    if list {
        for (kind, entries) in [("file", manifest.files()), ("setting", manifest.settings())] {
            for (name, digest) in entries {
                println!("{kind}\t{digest}\t{name}");
            }
        }
    }
    Ok(())
}
