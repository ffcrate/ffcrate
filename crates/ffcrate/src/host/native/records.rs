use crate::system::{Reply, Request, Status};
use ffcrate_db::records::{Collection, Store};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

type Key = (u64, u64);
static WATCHES: Mutex<BTreeMap<Key, Arc<AtomicBool>>> = Mutex::new(BTreeMap::new());

fn fail(message: impl Into<String>) -> Reply {
    Reply::error(Status::Failed, message.into())
}

pub(super) fn close(window: u64) {
    if let Ok(mut watches) = WATCHES.lock() {
        watches.retain(|(owner, _), live| {
            if *owner != window {
                return true;
            }
            live.store(false, Ordering::Release);
            false
        });
    }
}

pub(super) fn dispatch(window: u64, request: Request) {
    let finish = move |reply| super::finish(window, request.action, reply);
    let Some((namespace, name, verb, fields)) = Collection::fields(request.fields()) else {
        finish(fail("Invalid record collection"));
        return;
    };
    if verb == "stop" {
        if let [id] = fields
            && let Ok(id) = id.parse()
            && let Ok(mut watches) = WATCHES.lock()
        {
            if let Some(live) = watches.remove(&(window, id)) {
                live.store(false, Ordering::Release);
            }
            finish(Reply::ready(Vec::new()));
        } else {
            finish(fail("Invalid record subscription"));
        }
        return;
    }
    let watch = verb == "watch";
    let key = (window, request.action);
    let live = Arc::new(AtomicBool::new(true));
    if watch {
        let Ok(mut watches) = WATCHES.lock() else {
            finish(fail("Record subscriptions are unavailable"));
            return;
        };
        if watches.len() >= 64 && !watches.contains_key(&key) {
            finish(fail("Too many record subscriptions"));
            return;
        }
        if let Some(previous) = watches.insert(key, Arc::clone(&live)) {
            previous.store(false, Ordering::Release);
        }
    }
    let (namespace, name, verb, fields) = (
        namespace.to_owned(),
        name.to_owned(),
        verb.to_owned(),
        fields.to_vec(),
    );
    let worker_live = Arc::clone(&live);
    let spawn = std::thread::Builder::new()
        .name("ffcrate-records".into())
        .spawn(move || {
            let result = (|| {
                #[cfg(all(feature = "mobile", any(target_os = "ios", target_os = "android")))]
                let paths = super::super::mobile_paths();
                #[cfg(not(all(
                    feature = "mobile",
                    any(target_os = "ios", target_os = "android")
                )))]
                let paths = ffcrate_files::Paths::desktop(&namespace);
                let dir = paths
                    .map_err(|error| error.to_string())?
                    .data
                    .path()
                    .join("records")
                    .join(namespace);
                std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
                let mut store = Store::open(dir.join("records.sqlite3"), &name)
                    .map_err(|error| error.to_string())?;
                if !watch {
                    finish(store.request(&verb, &fields));
                    return Ok(());
                }

                let mut sent = None;
                while worker_live.load(Ordering::Acquire) {
                    let revision = store.revision().map_err(|error| error.to_string())?;
                    if sent != Some(revision) {
                        let page = store.watch_page(&fields);
                        sent = ffcrate_db::records::Page::from_reply(&page)
                            .map(|value| value.revision);
                        if worker_live.load(Ordering::Acquire) {
                            finish(page);
                        }
                        if sent.is_none() {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(250));
                }
                Ok::<_, String>(())
            })();
            if let Err(message) = result
                && worker_live.load(Ordering::Acquire)
            {
                finish(fail(message));
            }
            if watch {
                release(key, &worker_live);
            }
        });
    if spawn.is_err() {
        if watch {
            release(key, &live);
        }
        finish(fail("Could not start the record store worker"));
    }
}

fn release(key: Key, owner: &Arc<AtomicBool>) {
    if let Ok(mut watches) = WATCHES.lock()
        && watches
            .get(&key)
            .is_some_and(|live| Arc::ptr_eq(live, owner))
    {
        watches.remove(&key);
    }
}
