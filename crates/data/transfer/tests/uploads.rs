use ffcrate_http::UploadCheckpoint;
use ffcrate_system::Source;
use ffcrate_transfer::{
    Control, State,
    upload::{
        BackgroundCommand, BackgroundProtocol, BackgroundStatus, BackgroundTransport,
        BackgroundUpload, Upload, UploadClient, UploadProgress, UploadQueue,
    },
};
use std::{cell::Cell, fs, io};

#[test]
fn upload_reopens_after_a_lost_patch_acknowledgement() {
    let directory = std::env::temp_dir().join(format!("ffcrate-upload-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join("file");
    fs::write(&source, b"abcdefghijkl").unwrap();
    let root = directory.join("queue");
    let upload = Upload::new(
        1,
        "https://example.test/tus/abcdef",
        &Source::new(source.to_str().unwrap()).unwrap(),
        128,
    )
    .unwrap()
    .chunk_size(4);
    let queue = UploadQueue::open(&root).unwrap();
    queue.enqueue(upload).unwrap();
    let mut accepted: Vec<u8> = Vec::new();
    let error = queue.advance_with(1, |_, segment| {
        if let Some((offset, bytes)) = segment {
            assert_eq!(offset, 0);
            accepted.extend(bytes);
            Err(io::Error::other("connection broke after PATCH"))
        } else {
            Ok(UploadCheckpoint {
                status: 200,
                offset: Some(0),
                length: Some(12),
            })
        }
    });
    assert!(error.is_err());
    drop(queue);
    fs::write(&source, b"modification").unwrap();
    let queue = UploadQueue::open(&root).unwrap();
    assert_eq!(queue.control(1, Control::Inspect).unwrap().sent, 0);
    for expected in [8, 12] {
        let status = queue
            .advance_with(1, |_, segment| {
                if let Some((offset, bytes)) = segment {
                    assert_eq!(offset, accepted.len() as u64);
                    accepted.extend(bytes);
                    Ok(UploadCheckpoint {
                        status: 204,
                        offset: Some(accepted.len() as u64),
                        length: None,
                    })
                } else {
                    Ok(UploadCheckpoint {
                        status: 200,
                        offset: Some(accepted.len() as u64),
                        length: Some(12),
                    })
                }
            })
            .unwrap();
        assert_eq!(status.sent, expected);
    }
    assert_eq!(accepted, b"abcdefghijkl");
    assert_eq!(
        queue.control(1, Control::Inspect).unwrap().state,
        State::Complete
    );
    fs::remove_dir_all(directory).unwrap();
}

#[test]
fn bits_completion_survives_queue_reopen_before_os_acknowledgement() {
    struct Bits {
        calls: Cell<usize>,
        fail_ack: Cell<bool>,
    }
    impl BackgroundTransport for Bits {
        fn supports(&self, protocol: BackgroundProtocol) -> bool {
            protocol == BackgroundProtocol::Bits
        }
        fn apply(
            &self,
            job: &BackgroundUpload<'_>,
            command: BackgroundCommand,
        ) -> io::Result<BackgroundStatus> {
            assert_eq!(job.protocol, BackgroundProtocol::Bits);
            assert_eq!(fs::read(&job.stage)?, b"asset");
            let calls = self.calls.get();
            self.calls.set(calls + 1);
            assert_eq!(
                command,
                if calls == 0 {
                    BackgroundCommand::Ensure
                } else {
                    BackgroundCommand::Inspect
                }
            );
            Ok(if calls == 0 {
                BackgroundStatus::Pending(2)
            } else {
                BackgroundStatus::Complete
            })
        }
        fn acknowledge(&self, job: &BackgroundUpload<'_>) -> io::Result<()> {
            assert!(job.stage.exists());
            if self.fail_ack.replace(false) {
                Err(io::Error::other("OS acknowledgement unavailable"))
            } else {
                Ok(())
            }
        }
    }

    let directory =
        std::env::temp_dir().join(format!("ffcrate-bits-complete-{}", std::process::id()));
    fs::create_dir_all(&directory).unwrap();
    let source = directory.join("file");
    fs::write(&source, b"asset").unwrap();
    let upload = Upload::new(
        1,
        "https://example.test/bits/asset",
        &Source::new(source.to_str().unwrap()).unwrap(),
        128,
    )
    .unwrap();
    let client = UploadClient::new("example.upload").unwrap();
    let enqueue = client.enqueue_bits(1, &upload);
    let inspect = client.control(2, 1, Control::Inspect);
    let bits = Bits {
        calls: Cell::new(0),
        fail_ack: Cell::new(true),
    };
    let root = directory.join("queue");
    let queue = UploadQueue::open(&root).unwrap();
    let reply = queue
        .request_background(&enqueue.fields()[1..], &bits)
        .unwrap();
    assert_eq!(UploadProgress::from_reply(&reply).unwrap().sent, 2);
    let reply = queue
        .request_background(&inspect.fields()[1..], &bits)
        .unwrap();
    assert!(
        reply
            .message()
            .unwrap()
            .contains("OS acknowledgement unavailable")
    );
    drop(queue);
    let queue = UploadQueue::open(&root).unwrap();
    let reply = queue
        .request_background(&inspect.fields()[1..], &bits)
        .unwrap();
    assert_eq!(
        UploadProgress::from_reply(&reply).unwrap().state,
        State::Complete
    );
    assert_eq!(bits.calls.get(), 2);
    assert!(!root.join("1.upload").exists());
    fs::remove_dir_all(directory).unwrap();
}
