use crate::{Attachment, Incoming};
use ffcrate_system::{Reply, Status, wire};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: u64 = 128 * 1024 * 1024;
const FILES: usize = 16;
const QUEUE_LIMIT: usize = 64;

/// One application-owned inbox directory. A ready entry contains a committed packet.
pub struct Inbox(PathBuf);
impl Inbox {
    pub fn open(path: impl Into<PathBuf>) -> io::Result<Self> {
        let path = path.into();
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn receive(
        &self,
        title: &str,
        text: &str,
        url: &str,
        files: &[Attachment],
    ) -> io::Result<Incoming> {
        if files.len() > FILES
            || (text.is_empty() && url.is_empty() && title.is_empty() && files.is_empty())
        {
            return Err(io::Error::other("Empty or oversized share"));
        }
        if self.0.read_dir()?.take(QUEUE_LIMIT).count() >= QUEUE_LIMIT {
            return Err(io::Error::other("The application's share inbox is full"));
        }
        let mut random = [0; 16];
        ffcrate_crypto::secure_random(&mut random)?;
        let id = wire::hex(&random);
        let stage = self.0.join(format!(".{id}"));
        let ready = self.0.join(&id);
        fs::create_dir(&stage)?;
        let staged = (|| {
            let mut item = Incoming {
                id,
                title: trim(title),
                text: trim(text),
                url: trim(url),
                attachments: Vec::new(),
            };
            let mut remaining = LIMIT;
            for (index, file) in files.iter().enumerate() {
                let name = trim(&file.name);
                if name.trim().is_empty() {
                    return Err(io::Error::other("Missing shared filename"));
                }
                let source = fs::File::open(Path::new(&file.source))?;
                if !source.metadata()?.is_file() {
                    return Err(io::Error::other("Shared source is not a regular file"));
                }
                let generated = format!("{index}-{}", safe_name(&name));
                let mut output = fs::File::create(stage.join(&generated))?;
                let written = io::copy(&mut source.take(remaining + 1), &mut output)?;
                if written > remaining {
                    return Err(io::Error::other("Shared attachments exceed the size limit"));
                }
                output.sync_all()?;
                remaining -= written;
                let mime = if file.media_type == "application/pdf"
                    || name.to_ascii_lowercase().ends_with(".pdf")
                {
                    validate_pdf(&stage.join(&generated))?;
                    "application/pdf"
                } else {
                    &file.media_type
                };
                item.attachments.push(Attachment {
                    name,
                    media_type: trim(mime),
                    source: ready.join(generated).to_string_lossy().into_owned(),
                });
            }
            write_packet(&stage, &item)?;
            fs::rename(&stage, ready)?;
            Ok(item)
        })();
        if staged.is_err() {
            let _ = fs::remove_dir_all(&stage);
        }
        staged
    }

    pub fn read(&self) -> io::Result<Option<Incoming>> {
        let mut candidates: Vec<_> = self
            .0
            .read_dir()?
            .filter_map(Result::ok)
            .filter(|entry| valid_id(&entry.file_name().to_string_lossy()))
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .collect();
        candidates.sort_by_key(|entry| entry.metadata().and_then(|value| value.modified()).ok());
        for entry in candidates {
            let packet = match fs::File::open(entry.path().join("share.packet")) {
                Ok(file) => file,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            let mut text = String::new();
            packet.take(256 * 1024 + 1).read_to_string(&mut text)?;
            let item = Reply::decode(&text)
                .and_then(|reply| Incoming::from_reply(&reply))
                .ok_or_else(|| io::Error::other("Malformed share inbox entry"))?;
            if entry.file_name().to_string_lossy() != item.id
                || item.attachments.iter().any(|file| {
                    let path = Path::new(&file.source);
                    path.parent() != Some(entry.path().as_path())
                        || !path.symlink_metadata().is_ok_and(|entry| entry.is_file())
                })
            {
                return Err(io::Error::other(
                    "Shared attachments must stay inside the inbox entry",
                ));
            }
            return Ok(Some(item));
        }
        Ok(None)
    }

    pub fn acknowledge(&self, id: &str) -> io::Result<()> {
        if !valid_id(id) {
            return Err(io::Error::other("Invalid share identity"));
        }
        match fs::rename(
            self.0.join(id).join("share.packet"),
            self.0.join(id).join("accepted.packet"),
        ) {
            Err(error)
                if error.kind() == io::ErrorKind::NotFound
                    && self.0.join(id).join("accepted.packet").is_file() =>
            {
                Ok(())
            }
            result => result,
        }
    }

    pub fn release(&self, id: &str) -> io::Result<()> {
        if !valid_id(id) {
            return Err(io::Error::other("Invalid share identity"));
        }
        let path = self.0.join(id);
        if !path.join("accepted.packet").is_file() {
            return Err(io::Error::other(
                "Acknowledge this share before releasing it",
            ));
        }
        fs::remove_dir_all(path)
    }

    #[doc(hidden)]
    pub fn request(&self, fields: &[String]) -> Reply {
        let result = match fields {
            [verb] if verb == "read" => self
                .read()
                .map(|item| item.map_or_else(Vec::new, |item| item.fields())),
            [verb, id] if verb == "ack" => self.acknowledge(id).map(|()| Vec::new()),
            [verb, id] if verb == "release" => self.release(id).map(|()| Vec::new()),
            [verb, name, media_type, source] if verb == "import" => self
                .receive(
                    "",
                    "",
                    "",
                    &[Attachment {
                        name: name.clone(),
                        media_type: media_type.clone(),
                        source: source.clone(),
                    }],
                )
                .map(|item| item.fields()),
            _ => Err(io::Error::other("Unknown share inbox operation")),
        };
        result.map_or_else(
            |error| Reply::error(Status::Failed, error.to_string()),
            Reply::ready,
        )
    }
}

fn trim(value: &str) -> String {
    value.chars().take(4096).collect()
}
fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}
fn safe_name(name: &str) -> String {
    let path: String = name
        .chars()
        .take(128)
        .map(|character| {
            if character.is_ascii_alphanumeric() || "-_. ".contains(character) {
                character
            } else {
                '_'
            }
        })
        .collect();
    let label = path.trim_matches(['.', ' ']);
    if label.is_empty() {
        "attachment".into()
    } else {
        label.into()
    }
}

fn validate_pdf(path: &Path) -> io::Result<()> {
    let mut signature = [0; 5];
    fs::File::open(path)?.read_exact(&mut signature)?;
    if &signature != b"%PDF-" {
        return Err(io::Error::other("The shared file has no PDF header"));
    }
    Ok(())
}

fn write_packet(path: &Path, item: &Incoming) -> io::Result<()> {
    let packet = Reply::ready(item.fields()).encode();
    if packet.len() > ffcrate_system::MAX_PACKET_BYTES {
        return Err(io::Error::other("Shared metadata is too large"));
    }
    let mut output = fs::File::create(path.join("share.packet"))?;
    output.write_all(packet.as_bytes())?;
    output.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_delivery_until_acknowledged_and_retains_attachment_until_released() {
        let mut nonce = [0; 8];
        ffcrate_crypto::secure_random(&mut nonce).unwrap();
        let root = std::env::temp_dir().join(format!("ffcrate-share-{}", wire::hex(&nonce)));
        fs::create_dir(&root).unwrap();
        let source = root.join("document");
        fs::write(&source, b"not a PDF").unwrap();
        let make = || Inbox::open(root.join("inbox")).unwrap();
        let file = Attachment {
            name: "lesson".into(),
            media_type: "application/pdf".into(),
            source: source.to_str().unwrap().into(),
        };
        assert!(make().receive("", "", "", &[file.clone()]).is_err());
        assert!(make().read().unwrap().is_none());
        fs::write(source, b"%PDF-1.7\n").unwrap();
        let received = make()
            .receive("Lesson", "Enjoy", "https://example.test/", &[file])
            .unwrap();
        assert_eq!(make().read().unwrap(), Some(received.clone()));
        assert!(make().release(&received.id).is_err());
        make().acknowledge(&received.id).unwrap();
        make().acknowledge(&received.id).unwrap();
        assert!(make().read().unwrap().is_none());
        assert!(Path::new(&received.attachments[0].source).exists());
        make().release(&received.id).unwrap();
        fs::remove_dir_all(root).unwrap();
    }
}
