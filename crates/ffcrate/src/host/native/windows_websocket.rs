use crate::system::{Reply, Request, Status, wire};
use ffcrate_http::WindowsWebSocket;
use ffcrate_network::websocket::WebSocketUrl;
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};

const LIMIT: usize = 48 * 1024;
type Key = (u64, u64);
static CLIENTS: Mutex<BTreeMap<Key, Client>> = Mutex::new(BTreeMap::new());

struct Client {
    stage: Arc<Stage>,
    writes: SyncSender<Write>,
}
#[derive(Default)]
struct Stage {
    ready: AtomicBool,
    closing: AtomicBool,
    discard: AtomicBool,
}
struct Write {
    callback: u64,
    text: bool,
    bytes: Vec<u8>,
}

fn fail(message: impl Into<String>) -> Reply {
    Reply::error(Status::Failed, message.into())
}

pub(super) fn close(window: u64) {
    if let Ok(mut clients) = CLIENTS.lock() {
        clients.retain(|(owner, _), client| {
            if *owner != window {
                return true;
            }
            client.stage.discard.store(true, Ordering::Release);
            client.stage.closing.store(true, Ordering::Release);
            false
        });
    }
}

pub(super) fn dispatch(window: u64, request: Request) {
    let finish = |reply| super::finish(window, request.action, reply);
    let [verb, id, value] = request.fields() else {
        finish(fail("Invalid WebSocket request"));
        return;
    };
    let Some(id) = id.parse::<u64>().ok().filter(|id| *id != 0) else {
        finish(fail("Invalid WebSocket identity"));
        return;
    };
    let key = (window, id);
    let Ok(mut clients) = CLIENTS.lock() else {
        finish(fail("WebSockets are unavailable"));
        return;
    };
    if verb == "open" {
        let Some(url) = WebSocketUrl::parse(value.clone()) else {
            finish(fail("Invalid WebSocket URL"));
            return;
        };
        if clients.len() >= 32 || clients.contains_key(&key) {
            finish(fail("Duplicate WebSocket or connection limit reached"));
            return;
        }
        let (writes, queue) = mpsc::sync_channel(10);
        let stage = Arc::new(Stage::default());
        let worker = Arc::clone(&stage);
        let callback = request.action;
        if thread::Builder::new()
            .name("ffcrate-websocket-read".into())
            .spawn(move || {
                run(key, callback, worker, queue, url);
            })
            .is_err()
        {
            finish(fail("Could not start WebSocket worker"));
            return;
        }
        clients.insert(key, Client { writes, stage });
        return;
    }
    let client = clients.get(&key);
    if verb == "close" {
        if let Some(client) = client {
            client.stage.closing.store(true, Ordering::Release);
        }
        finish(Reply::ready(Vec::new()));
        return;
    }
    let Some(client) = client.filter(|client| {
        client.stage.ready.load(Ordering::Acquire) && !client.stage.closing.load(Ordering::Acquire)
    }) else {
        finish(fail("WebSocket is not open"));
        return;
    };
    let text = verb == "text";
    let bytes = match verb.as_str() {
        "text" if value.len() <= LIMIT => Some(value.as_bytes().to_vec()),
        "binary" if value.len() <= LIMIT * 2 => wire::unhex(value),
        _ => None,
    };
    let Some(bytes) = bytes else {
        finish(fail("Invalid WebSocket message"));
        return;
    };
    if client
        .writes
        .try_send(Write {
            callback: request.action,
            text,
            bytes,
        })
        .is_err()
    {
        finish(fail("WebSocket send queue is full"));
    }
}

fn run(key: Key, callback: u64, stage: Arc<Stage>, queue: Receiver<Write>, url: WebSocketUrl) {
    let event = |fields: Vec<String>| {
        if !stage.discard.load(Ordering::Acquire) {
            super::finish(key.0, callback, Reply::ready(fields));
        }
    };
    let result = (|| {
        let peer = Arc::new(WindowsWebSocket::open(url.as_str()).map_err(|error| (1006, error))?);
        if stage.closing.load(Ordering::Acquire) {
            return Ok((1000, String::new()));
        }
        let writer = Arc::clone(&peer);
        let send_stage = Arc::clone(&stage);
        let worker = thread::Builder::new()
            .name("ffcrate-websocket-write".into())
            .spawn(move || send_loop(key.0, &send_stage, &writer, queue))
            .map_err(|error| (1006, error.to_string()))?;
        stage.ready.store(true, Ordering::Release);
        event(vec!["open".into(), key.1.to_string()]);
        let result = receive(key.1, &peer, &stage, &event);
        stage.closing.store(true, Ordering::Release);
        let _ = worker.join();
        result
    })();
    stage.ready.store(false, Ordering::Release);
    if let Ok(mut clients) = CLIENTS.lock()
        && clients
            .get(&key)
            .is_some_and(|client| Arc::ptr_eq(&client.stage, &stage))
    {
        clients.remove(&key);
    }
    let (code, reason) = result.unwrap_or_else(|error| error);
    event(vec![
        "closed".into(),
        key.1.to_string(),
        code.to_string(),
        reason,
    ]);
}

fn receive(
    id: u64,
    socket: &WindowsWebSocket,
    stage: &Stage,
    event: &impl Fn(Vec<String>),
) -> Result<(u16, String), (u16, String)> {
    let mut buffer = vec![0; LIMIT];
    let mut message = Vec::new();
    loop {
        let (count, kind) = match socket.receive(&mut buffer) {
            Ok(value) => value,
            Err(error) if stage.closing.load(Ordering::Acquire) => {
                let _ = error;
                return Ok((1000, String::new()));
            }
            Err(error) => return Err((1006, error.to_string())),
        };
        if kind == 4 {
            return Ok(socket.close_status());
        }
        if count > buffer.len() || message.len() + count > LIMIT {
            return Err((1009, "WebSocket message exceeds its size limit".into()));
        }
        message.extend_from_slice(&buffer[..count]);
        if kind == 0 || kind == 2 {
            let value = if kind == 0 {
                wire::hex(&message)
            } else {
                String::from_utf8(std::mem::take(&mut message))
                    .map_err(|_| (1007, "Invalid WebSocket text".into()))?
            };
            event(vec![
                if kind == 0 { "binary" } else { "text" }.into(),
                id.to_string(),
                value,
            ]);
            message.clear();
        }
    }
}

fn send_loop(window: u64, stage: &Stage, socket: &WindowsWebSocket, queue: Receiver<Write>) {
    while !stage.closing.load(Ordering::Acquire) {
        match queue.recv_timeout(Duration::from_millis(100)) {
            Ok(write) => {
                let result = socket.send(write.text, &write.bytes);
                if !stage.discard.load(Ordering::Acquire) {
                    let reply = result.map_or_else(
                        |error| fail(error.to_string()),
                        |_| Reply::ready(Vec::new()),
                    );
                    super::finish(window, write.callback, reply);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    socket.shutdown(1000);
    if !stage.discard.load(Ordering::Acquire) {
        for write in queue.try_iter() {
            super::finish(window, write.callback, fail("WebSocket is closing"));
        }
    }
}
