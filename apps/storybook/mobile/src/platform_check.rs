use ffcrate::{
    assets::Asset,
    cache,
    db::{
        self,
        query::{Column, Table},
    },
    files, local_auth, mobile, ota, secrets, storage,
};
use std::{
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub fn run(icon: &Path) -> String {
    match check_services(icon) {
        Ok((vault, auth)) => format!(
            "Files, assets, cache, storage, SQLite, media, image decoding and signed updates passed. {vault} Authentication {auth}."
        ),
        Err(error) => format!("A device service check failed. {error}"),
    }
}

fn check_services(icon: &Path) -> Result<(&'static str, String), String> {
    let paths = mobile::paths().map_err(|error| error.to_string())?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let scratch = paths
        .temporary
        .directory(format!("ffcrate-probe-{stamp}"))
        .map_err(|error| error.to_string())?;
    scratch
        .create(files::Create {
            parents: true,
            exist_ok: false,
        })
        .map_err(|error| error.to_string())?;
    let result = verify(&scratch, icon, stamp);
    let _ = scratch.delete_tree();
    result
}

fn verify(
    scratch: &files::Directory,
    icon: &Path,
    stamp: u128,
) -> Result<(&'static str, String), String> {
    let io = |error: std::io::Error| error.to_string();
    let input = scratch.file("note.txt").map_err(io)?;
    input.write("FFCrate".as_bytes()).map_err(io)?;
    if input.text().map_err(io)? != "FFCrate" {
        return Err("files round trip".into());
    }
    let copy = scratch.file("icon.png").map_err(io)?;
    Asset::file(icon)
        .materialize(&copy, 1024 * 1024)
        .map_err(io)?;
    let raster = mobile::rasterize_square(copy.path(), 64)?;
    if !raster.iter().any(|pixel| pixel[3] > 0) {
        return Err("asset image did not decode".into());
    }
    let library = ffcrate::media_library::Library::open(scratch.directory("media").map_err(io)?)
        .map_err(io)?;
    library.create_album("Samples").map_err(io)?;
    library
        .import(&copy, Some(Path::new("Samples")))
        .map_err(io)?;
    if library
        .albums()
        .map_err(io)?
        .first()
        .map(|album| album.items)
        != Some(1)
    {
        return Err("media library did not index its imported asset".into());
    }
    let cache = cache::Cache::open(
        cache::Config::new(scratch.path().join("cache"))
            .group(cache::GroupConfig::new("assets", cache::Limits::default())),
    )
    .map_err(io)?;
    cache.put("assets", "note", &b"FFCrate"[..]).map_err(io)?;
    let (_, mut cached) = cache
        .get("assets", "note")
        .map_err(io)?
        .ok_or("cache miss")?;
    let mut value = String::new();
    cached.read_to_string(&mut value).map_err(io)?;
    if value != "FFCrate" {
        return Err("cache data differs".into());
    }
    let mut store = storage::Store::open(scratch.path().join("state")).map_err(io)?;
    store
        .set("order", storage::Value::Integer(42))
        .map_err(io)?;
    store.sync().map_err(io)?;
    drop(store);
    let store = storage::Store::open(scratch.path().join("state")).map_err(io)?;
    if store.get("order") != Some(storage::Value::Integer(42)) {
        return Err("mapped data did not persist".into());
    }
    let database = |error: db::Error| error.to_string();
    const ORDERS: Table = Table::new("orders");
    const ID: Column<i64> = ORDERS.column("id");
    const NOTE: Column<String> = ORDERS.column("note");
    const DATA: Column<Vec<u8>> = ORDERS.column("data");
    let mut db = db::Connection::open(scratch.path().join("story.db")).map_err(database)?;
    db.migrate(&[db::Migration {
        version: 1,
        sql: "CREATE TABLE orders (id INTEGER PRIMARY KEY, note TEXT, data BLOB);",
    }])
    .map_err(database)?;
    db.apply(&ORDERS.insert([ID.set(42), NOTE.set("verified"), DATA.set(&[7, 8])]))
        .map_err(database)?;
    let order = ORDERS.query().filter(ID.eq(42));
    let rows = db
        .fetch(&order.clone().select((NOTE, DATA)))
        .map_err(database)?;
    if rows != [("verified".to_owned(), vec![7, 8])] {
        return Err("SQLite readback differs".into());
    }
    let rolled_back = db.transaction(|db| {
        db.apply(&ORDERS.delete(ID.eq(42)))?;
        Err::<(), _>(db::Error {
            code: None,
            message: "rollback probe".into(),
        })
    });
    if rolled_back.is_ok() || db.fetch(&order.select(ID)).map_err(database)? != [42] {
        return Err("SQLite rollback did not restore its row".into());
    }
    let credentials = |error: secrets::Error| error.to_string();
    let vault = secrets::Secrets::new("storybook-platform-check").map_err(credentials)?;
    let key = format!("probe-{stamp}");
    let vault_status = match vault.set(&key, b"sample") {
        Ok(()) => {
            let secret = vault.get(&key, "Verify the test secret");
            vault.remove(&key).map_err(credentials)?;
            if secret.map_err(credentials)?.as_deref() != Some(b"sample") {
                return Err("protected data differs".into());
            }
            "Keychain/Keystore passed."
        }
        #[cfg(all(target_os = "ios", target_abi = "sim"))]
        Err(secrets::Error::Unsupported) => "Keychain requires a provisioned entitlement.",
        Err(error) => return Err(credentials(error)),
    };
    signed_release()?;
    let auth = match local_auth::availability(local_auth::Policy::DeviceOwner) {
        Ok(method) => format!("available via {method:?}"),
        Err(error) => format!("availability returned {error}"),
    };
    Ok((vault_status, auth))
}

fn signed_release() -> Result<(), String> {
    struct Fixture;
    impl ota::Transport for Fixture {
        fn download(&self, url: &str, destination: &Path, limit: u64) -> Result<(), String> {
            let content: &[u8] = match url {
                "https://storybook.invalid/mobile-index" => {
                    include_bytes!("../fixture/update.ffcrate")
                }
                "https://storybook.invalid/sample.apk" => include_bytes!("../fixture/payload.txt"),
                _ => return Err("unknown fixture URL".into()),
            };
            if content.len() as u64 > limit {
                return Err("fixture exceeds its size limit".into());
            }
            std::fs::write(destination, content).map_err(|error| error.to_string())
        }
    }
    let config = ota::Config::new(
        "local.factory.ffcrate.storybook",
        "mobile-test",
        ota::Version(0, 1, 0, 0),
    )
    .source("https://storybook.invalid/mobile-index")
    .public_key(include_str!("../fixture/public.hex").trim())?;
    let checked = ota::Updater::new(config)?.transport(Fixture).check()?;
    let offer = checked
        .offer
        .ok_or_else(|| format!("signed fixture rejected: {:?}", checked.sources))?;
    #[cfg(target_os = "android")]
    if offer.stage()?.version() != ota::Version(0, 2, 0, 0) {
        return Err("wrong Android fixture release".into());
    }
    #[cfg(target_os = "ios")]
    if offer.app_store_url()? != "https://apps.apple.com/app/id0000000000" {
        return Err("wrong iOS fixture storefront".into());
    }
    Ok(())
}
