//! Build a COFF resource object so the package needs no resource compiler.
use std::{env, fs, path::Path};

const MANIFEST: &[u8] = include_bytes!("windows-app.manifest");

pub fn link(ico: &Path, bin: &str) {
    println!("cargo:rerun-if-changed={}", ico.display());
    println!(
        "cargo:rerun-if-changed={}",
        Path::new(file!())
            .with_file_name("windows-app.manifest")
            .display()
    );
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let arch = env::var("CARGO_CFG_TARGET_ARCH").expect("target architecture");
    let (machine, relocation) = match arch.as_str() {
        "x86_64" => (0x8664, 0x0003),
        "aarch64" => (0xaa64, 0x0002),
        "x86" => (0x014c, 0x0007),
        _ => panic!("unsupported Windows architecture {arch}"),
    };
    let bytes = fs::read(ico).expect("read FFCrate icon");
    let object = Path::new(&env::var_os("OUT_DIR").unwrap()).join("app-resources.obj");
    fs::write(&object, resource_object(&bytes, machine, relocation))
        .expect("write Windows resources");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bin={bin}=/MANIFEST:NO");
    }
    println!("cargo:rustc-link-arg-bin={bin}={}", object.display());
}

fn resource_object(ico: &[u8], machine: u16, relocation: u16) -> Vec<u8> {
    assert_eq!(ico.get(..4), Some(&[0, 0, 1, 0][..]));
    let frame_count = get16(ico, 4) as usize;
    assert!((1..=64).contains(&frame_count));
    let resource_count = frame_count + 2;
    let type_icons = 40;
    let type_group = type_icons + 16 + frame_count * 8;
    let type_manifest = type_group + 24;
    let languages = type_manifest + 24;
    let dictionaries = languages + resource_count * 24;
    let mut section = vec![0; dictionaries + resource_count * 16];
    count(&mut section, 0, 3);
    entry(&mut section, 16, 3, dir(type_icons));
    entry(&mut section, 24, 14, dir(type_group));
    entry(&mut section, 32, 24, dir(type_manifest));
    count(&mut section, type_icons, frame_count);
    count(&mut section, type_group, 1);
    count(&mut section, type_manifest, 1);
    let mut group = ico[..6].to_vec();
    let mut data_entries = Vec::with_capacity(resource_count);
    for index in 0..frame_count {
        let record = 6 + 16 * index;
        let length = get32(ico, record + 8) as usize;
        let offset = get32(ico, record + 12) as usize;
        let id = index as u32 + 1;
        group.extend_from_slice(&ico[record..record + 12]);
        group.extend_from_slice(&(id as u16).to_le_bytes());
        data_entries.push(&ico[offset..offset + length]);
        entry(
            &mut section,
            type_icons + 16 + index * 8,
            id,
            dir(languages + index * 24),
        );
    }
    entry(
        &mut section,
        type_group + 16,
        1,
        dir(languages + frame_count * 24),
    );
    data_entries.push(&group);
    entry(
        &mut section,
        type_manifest + 16,
        1,
        dir(languages + (frame_count + 1) * 24),
    );
    data_entries.push(MANIFEST);
    for (index, bytes) in data_entries.iter().enumerate() {
        let language = languages + index * 24;
        let dictionary = dictionaries + index * 16;
        count(&mut section, language, 1);
        let locale = if index == frame_count + 1 { 0 } else { 0x409 };
        entry(&mut section, language + 16, locale, dictionary as u32);
        let data = section.len() as u32;
        word(&mut section, dictionary, data);
        word(&mut section, dictionary + 4, bytes.len() as u32);
        section.extend_from_slice(bytes);
        section.resize(section.len().next_multiple_of(4), 0);
    }
    let object_header = 60;
    let relocations = object_header + section.len();
    let symbols = relocations + data_entries.len() * 10;
    let mut object = vec![0; object_header];
    half(&mut object, 0, machine);
    half(&mut object, 2, 1);
    word(&mut object, 8, symbols as u32);
    word(&mut object, 12, 1);
    object[20..25].copy_from_slice(b".rsrc");
    word(&mut object, 36, section.len() as u32);
    word(&mut object, 40, object_header as u32);
    word(&mut object, 44, relocations as u32);
    half(&mut object, 52, data_entries.len() as u16);
    word(&mut object, 56, 0x4030_0040);
    object.extend(section);
    for index in 0..data_entries.len() {
        object.extend_from_slice(&((dictionaries + index * 16) as u32).to_le_bytes());
        object.extend_from_slice(&0_u32.to_le_bytes());
        object.extend_from_slice(&relocation.to_le_bytes());
    }
    object.extend_from_slice(b".rsrc\0\0\0");
    object.extend_from_slice(&[0, 0, 0, 0, 1, 0, 0, 0, 3, 0]);
    object.extend_from_slice(&4_u32.to_le_bytes());
    object
}
fn dir(at: usize) -> u32 {
    0x8000_0000 | at as u32
}
fn count(section: &mut [u8], at: usize, count: usize) {
    half(section, at + 14, count as u16);
}
fn entry(section: &mut [u8], at: usize, id: u32, offset: u32) {
    word(section, at, id);
    word(section, at + 4, offset);
}
fn half(bytes: &mut [u8], at: usize, value: u16) {
    bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
}
fn word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
fn get16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}
fn get32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}
