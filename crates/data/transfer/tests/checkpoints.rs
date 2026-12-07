use ffcrate_transfer::{
    BackgroundCommand, BackgroundDownload, BackgroundStatus, BackgroundTransport, Client, Control,
    Download, Progress, Queue, State,
};
use std::{
    cell::RefCell,
    fs,
    io::{self, Write},
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "ffcrate-transfer-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn resumption_trims_an_uncommitted_tail_and_publishes_only_verified_bytes() {
    let scratch = Scratch::new();
    let path = scratch.0.join("file.pdf");
    let bytes = b"%PDF-1.4\n test transfer";
    fs::write(&path, bytes).unwrap();
    let root = scratch.0.join("queue");
    let queue = Queue::open(&root).unwrap();
    let download = Download::new(
        1,
        path.to_str().unwrap(),
        "report.pdf",
        ffcrate_crypto::sha256(bytes),
        256,
    )
    .unwrap()
    .chunk_size(6);
    queue.enqueue(download).unwrap();
    assert_eq!(queue.advance(1).unwrap().received, 6);
    queue.pause(1).unwrap();
    fs::OpenOptions::new()
        .append(true)
        .open(root.join("1.part"))
        .unwrap()
        .write_all(b"interrupted")
        .unwrap();
    drop(queue);
    let queue = Queue::open(root).unwrap();
    assert_eq!(queue.inspect(1).unwrap().received, 6);
    assert_eq!(queue.inspect(1).unwrap().state, State::Paused);
    queue.resume(1).unwrap();
    let complete = (0..5)
        .map(|_| queue.advance(1).unwrap())
        .find(|progress| progress.state == State::Complete)
        .unwrap();
    assert_eq!(fs::read(complete.locator.unwrap()).unwrap(), bytes);
}

#[test]
fn cancellation_and_digest_mismatch_never_publish() {
    let scratch = Scratch::new();
    let source = scratch.0.join("file.pdf");
    fs::write(&source, b"test").unwrap();
    let queue = Queue::open(scratch.0.join("queue")).unwrap();
    let download = Download::new(7, source.to_str().unwrap(), "report.pdf", [0; 32], 16)
        .unwrap()
        .chunk_size(2);
    queue.enqueue(download).unwrap();
    assert_eq!(queue.advance(7).unwrap().received, 2);
    assert_eq!(queue.cancel(7).unwrap().received, 0);
    assert_eq!(queue.advance(7).unwrap().state, State::Cancelled);
    queue.resume(7).unwrap();
    queue.advance(7).unwrap();
    let failed = queue.advance(7).unwrap();
    assert_eq!(failed.state, State::Failed);
    assert_eq!(failed.locator, None);
    assert_eq!(failed.received, 0);
}

#[derive(Default)]
struct OsQueue(RefCell<Vec<(String, PathBuf, BackgroundCommand)>>);
impl BackgroundTransport for OsQueue {
    fn apply(
        &self,
        job: &BackgroundDownload<'_>,
        command: BackgroundCommand,
    ) -> io::Result<BackgroundStatus> {
        self.0
            .borrow_mut()
            .push((job.token.clone(), job.staging.clone(), command));
        if command == BackgroundCommand::Cancel && job.staging.is_file() {
            fs::remove_file(&job.staging)?;
        }
        if job.staging.is_file() {
            return Ok(BackgroundStatus::Downloaded(job.staging.clone()));
        }
        Ok(BackgroundStatus::Pending {
            received: 4,
            total: None,
        })
    }
}

fn background(queue: &Queue, os: &OsQueue, request: ffcrate_system::Request) -> Progress {
    let (namespace, fields) = request.fields().split_first().unwrap();
    Progress::from_reply(&queue.request_background(namespace, fields, os).unwrap()).unwrap()
}

#[test]
fn system_job_survives_queue_reopen_and_publishes_only_verified_bytes() {
    let scratch = Scratch::new();
    let os = OsQueue::default();
    let root = scratch.0.join("queue");
    let queue = Queue::open(&root).unwrap();
    let client = Client::new("dev.ffcrate.test").unwrap();
    let bytes = b"%PDF-1.4\n downloaded outside the process";
    let download = Download::new(
        1,
        "https://example.test/file.pdf",
        "report.pdf",
        ffcrate_crypto::sha256(bytes),
        256,
    )
    .unwrap();
    let started = background(&queue, &os, client.enqueue_background(10, &download));
    assert_eq!((started.state, started.received), (State::Queued, 4));
    let (token, path, command) = os.0.borrow()[0].clone();
    assert_eq!(command, BackgroundCommand::Ensure);
    assert!(queue.advance_next().unwrap().is_none());
    assert!(queue.advance(1).is_err());
    drop(queue);
    fs::write(&path, bytes).unwrap();
    let queue = Queue::open(root).unwrap();
    let paused = background(&queue, &os, client.control(10, 1, Control::Pause));
    assert_eq!((paused.state, paused.locator), (State::Paused, None));
    let done = background(&queue, &os, client.control(10, 1, Control::Resume));
    assert_eq!(done.state, State::Complete);
    assert_eq!(fs::read(done.locator.unwrap()).unwrap(), bytes);
    assert!(os.0.borrow().iter().all(|(value, _, _)| value == &token));
    assert!(!path.exists());
}

#[test]
fn failed_or_cancelled_system_job_retries_under_a_new_identity() {
    let scratch = Scratch::new();
    let os = OsQueue::default();
    let queue = Queue::open(scratch.0.join("queue")).unwrap();
    let client = Client::new("dev.ffcrate.test").unwrap();
    let bytes = b"expected";
    let download = Download::new(
        1,
        "https://example.test/file",
        "asset",
        ffcrate_crypto::sha256(bytes),
        32,
    )
    .unwrap();
    background(&queue, &os, client.enqueue_background(10, &download));
    let first = os.0.borrow()[0].clone();
    fs::write(&first.1, b"corrupt").unwrap();
    let failed = background(&queue, &os, client.control(10, 1, Control::Inspect));
    assert_eq!(failed.state, State::Failed);
    assert!(failed.error.unwrap().contains("SHA-256"));
    assert!(failed.locator.is_none());
    assert!(!first.1.exists());
    background(&queue, &os, client.control(10, 1, Control::Resume));
    let retry = os.0.borrow().last().unwrap().clone();
    assert_ne!(first.0, retry.0);
    let cancelled = background(&queue, &os, client.control(10, 1, Control::Cancel));
    assert_eq!(cancelled.state, State::Cancelled);
    fs::write(&retry.1, bytes).unwrap(); // Simulate a completion already in flight at cancellation.
    background(&queue, &os, client.control(10, 1, Control::Resume));
    let current = os.0.borrow().last().unwrap().clone();
    assert_ne!(retry.0, current.0);
    assert!(!retry.1.exists());
    assert_eq!(queue.inspect(1).unwrap().state, State::Queued);
    assert!(queue.inspect(1).unwrap().locator.is_none());
}
