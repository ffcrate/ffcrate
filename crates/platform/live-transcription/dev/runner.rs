//! Built into an isolated development executable by prepare.py, outside the FFCrate workspace.
use ffcrate_crypto::Sha256;
use ffcrate_live_transcription::{TinyAsrLanguage, tinyasr_language, tinyasr_languages};
use ffcrate_system::wire;
use ffcrate_transfer::{Download, Queue, State};
use std::{
    env,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use tinyasr::{Event, Files, Models, Options, Session, Word};

const PIN: &str = include_str!("asr-revision.txt");
const CATALOG: &str = include_str!("catalog.tsv");
const VAD: &str = "silero_vad.onnx.gz";
const LID: &str = "tinylid.bin.gz";
const RATE: usize = 16_000;
const FRAME: usize = RATE / 10;
const BACKLOG_FRAMES: usize = 1_200;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type AudioFrame = std::result::Result<Vec<f32>, String>;

fn main() {
    if let Err(error) = run() {
        let _ = emit("failed", &[error.to_string()]);
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [command, root, locale, arguments @ ..] = args.as_slice() else {
        return Err("Expected a command, data directory and language".into());
    };
    let root = Path::new(root);
    let queue = Queue::open(root.join("cache").join(PIN.trim()))?;
    if command == "asset" {
        let file = download(&queue, &asset(locale)?, |_| Ok(()))?;
        println!("{}", file.display());
        return Ok(());
    }
    let automatic = matches!(locale.as_str(), "auto" | "mul");
    let language = tinyasr_language(locale);
    if !automatic && language.is_none() {
        if matches!(command.as_str(), "model" | "install") {
            return emit("ready", &["model".into(), "unavailable".into()]);
        }
        return Err("This demo has no TinyASR pack for the selected language".into());
    }
    if matches!(command.as_str(), "model" | "install") {
        let assets = match language {
            Some(language) => vec![asset(language.asset)?, asset(VAD)?],
            None => vec![asset(LID)?],
        };
        return if command == "install" {
            install(&queue, &assets, false)?;
            emit("ready", &["model".into(), "available".into()])
        } else {
            let ready = assets.iter().all(|asset| cached(&queue, asset).is_some());
            emit(
                "ready",
                &[
                    "model".into(),
                    if ready { "available" } else { "downloadable" }.into(),
                ],
            )
        };
    }
    let default = arguments
        .first()
        .and_then(|tag| tinyasr_language(tag))
        .unwrap_or_else(|| tinyasr_language("en").expect("English TinyASR language"));
    let frames = match (command.as_str(), arguments) {
        ("sample", [_, clip]) => sample_frames(root, clip)?,
        ("sample", []) => sample_frames(root, "en")?,
        ("record", [_, rate]) | ("record", [rate]) => audio_frames(rate.parse()?)?,
        _ => return Err("Invalid TinyASR session arguments".into()),
    };
    emit("ready", &["started".into()])?;
    let mut transcript = Transcript::default();
    let mut models = ModelCache::default();
    if let Some(language) = language {
        recognize(
            models.get(&queue, language)?,
            language,
            frames.into_iter(),
            &mut transcript,
        )?;
    } else {
        let paths = install(&queue, &[asset(LID)?], true)?;
        let lid = tinylid::Model::from_bytes(&decompress(&paths[0], 16 * 1024 * 1024)?)?;
        if locale == "mul" {
            multilingual(&frames, &queue, &lid, default)?;
        } else {
            let mut prefix = Vec::new();
            let (language, confidence) = detect(&mut frames.iter(), &mut prefix, &lid)?
                .map_or((default, None), |(lang, score)| (lang, Some(score)));
            publish_language(language, confidence)?;
            recognize(
                models.get(&queue, language)?,
                language,
                prefix.into_iter().map(Ok).chain(frames),
                &mut transcript,
            )?;
        }
    }
    emit("ready", &["ended".into()])
}

fn publish_language(language: TinyAsrLanguage, confidence: Option<u8>) -> Result<()> {
    emit(
        "ready",
        &[
            "language".into(),
            language.locale.into(),
            confidence
                .map(|score| score.to_string())
                .unwrap_or_default(),
        ],
    )
}

#[derive(Default)]
struct ModelCache(Option<(&'static str, Models)>);

impl ModelCache {
    fn get(&mut self, queue: &Queue, language: TinyAsrLanguage) -> Result<&Models> {
        if self
            .0
            .as_ref()
            .is_none_or(|(pack, _)| *pack != language.asset)
        {
            self.0 = None;
            let paths = install(queue, &[asset(language.asset)?, asset(VAD)?], true)?;
            let mut model = Models::load(Files {
                asr: &decompress(&paths[0], 128 * 1024 * 1024)?,
                vad: &decompress(&paths[1], 8 * 1024 * 1024)?,
            })?;
            model.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
            self.0 = Some((language.asset, model));
        }
        Ok(&self.0.as_ref().expect("model loaded").1)
    }
}

fn recognize(
    inference: &Models,
    language: TinyAsrLanguage,
    frames: impl Iterator<Item = AudioFrame>,
    transcript: &mut Transcript,
) -> Result<()> {
    if !inference.langs().contains(&language.model_locale) {
        return Err("The language is missing from this pack".into());
    }
    let clock = Instant::now();
    let mut recognizer = Session::new(
        inference,
        &[language.model_locale],
        Options {
            clock: Some(Box::new(move || clock.elapsed().as_secs_f64())),
            ..Default::default()
        },
    );
    for frame in frames {
        transcript.publish(recognizer.push(&frame?))?;
    }
    transcript.publish(recognizer.finish())
}

fn multilingual(
    frames: &Receiver<AudioFrame>,
    queue: &Queue,
    lid: &tinylid::Model,
    preferred: TinyAsrLanguage,
) -> Result<()> {
    let mut language = preferred;
    let mut transcript = Transcript::default();
    let mut models = ModelCache::default();
    let mut last_reported = None;
    while let Ok(frame) = frames.recv() {
        let first = frame?;
        if !speech(&first) {
            continue;
        }
        let mut phrase = SpeechSegment {
            input: frames,
            first: Some(first),
            silence: 0,
            samples: 0,
        };
        let mut prefix = Vec::new();
        let confidence = detect(&mut phrase, &mut prefix, lid)?.map(|(detected, score)| {
            language = detected;
            score
        });
        if last_reported != Some(language.locale) {
            publish_language(language, confidence)?;
            last_reported = Some(language.locale);
        }
        recognize(
            models.get(queue, language)?,
            language,
            prefix.into_iter().map(Ok).chain(phrase),
            &mut transcript,
        )?;
    }
    Ok(())
}

struct SpeechSegment<'a> {
    input: &'a Receiver<AudioFrame>,
    first: Option<Vec<f32>>,
    silence: usize,
    samples: usize,
}

impl Iterator for SpeechSegment<'_> {
    type Item = AudioFrame;

    fn next(&mut self) -> Option<Self::Item> {
        if self.silence >= RATE * 6 / 10 || self.samples >= RATE * 12 {
            return None;
        }
        let frame = self
            .first
            .take()
            .map(Ok)
            .or_else(|| self.input.recv().ok())?;
        if let Ok(frame) = &frame {
            self.samples += frame.len();
            self.silence = if speech(frame) {
                0
            } else {
                self.silence + frame.len()
            };
        }
        Some(frame)
    }
}

fn speech(frame: &[f32]) -> bool {
    !frame.is_empty()
        && frame.iter().map(|value| value * value).sum::<f32>() >= frame.len() as f32 * 0.000036
}

fn detect(
    frames: impl Iterator<Item = AudioFrame>,
    prefix: &mut Vec<Vec<f32>>,
    model: &tinylid::Model,
) -> Result<Option<(TinyAsrLanguage, u8)>> {
    let mut voiced = Vec::new();
    let mut examined = 0;
    let mut checks = [(RATE, 0.85), (2 * RATE, 0.75), (5 * RATE, 0.64)]
        .into_iter()
        .peekable();
    for frame in frames {
        let frame = frame?;
        examined += frame.len();
        if speech(&frame) {
            voiced.extend_from_slice(&frame);
        }
        prefix.push(frame);
        if let Some((count, bar)) = checks
            .peek()
            .copied()
            .filter(|(count, _)| voiced.len() >= *count)
        {
            checks.next();
            if let Some(verdict) = language_vote(model, &voiced[..count], bar) {
                return Ok(Some(verdict));
            }
        }
        if voiced.len() >= 10 * RATE || examined >= 20 * RATE {
            break;
        }
    }
    Ok((voiced.len() >= RATE / 2)
        .then(|| language_vote(model, &voiced, 0.60))
        .flatten())
}

fn language_vote(
    model: &tinylid::Model,
    voiced: &[f32],
    bar: f32,
) -> Option<(TinyAsrLanguage, u8)> {
    let probabilities = model.predict(voiced, tinylid::Mode::Fast);
    let rankings = model.top(&probabilities, 2);
    let (winner, confidence) = rankings.first().copied()?;
    let next = rankings.get(1).map_or(0.0, |(_, score)| *score);
    if confidence < bar || confidence - next < 0.15 {
        return None;
    }
    let language = tinyasr_languages().find(|lang| lang.detector_class == Some(winner))?;
    Some((language, (100.0 * confidence).round() as u8))
}

struct Asset {
    id: u64,
    name: &'static str,
    size: u64,
    sha: [u8; 32],
}

fn asset(name: &str) -> Result<Asset> {
    for (index, line) in CATALOG.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        let [filename, size, hash] = fields.as_slice() else {
            return Err("Malformed TinyASR catalogue".into());
        };
        if *filename == name {
            let sha = wire::unhex(hash)
                .and_then(|bytes| bytes.try_into().ok())
                .ok_or("Invalid TinyASR digest")?;
            return Ok(Asset {
                id: index as u64 + 1,
                name: filename,
                size: size.parse()?,
                sha,
            });
        }
    }
    Err("Unknown TinyASR asset".into())
}

fn cached(queue: &Queue, asset: &Asset) -> Option<PathBuf> {
    let path = PathBuf::from(queue.inspect(asset.id).ok()?.locator?);
    let mut file = File::open(&path).ok()?;
    if file.metadata().ok()?.len() != asset.size {
        return None;
    }
    let mut bytes = [0; 65536];
    let mut digest = Sha256::new();
    loop {
        let size = file.read(&mut bytes).ok()?;
        if size == 0 {
            break;
        }
        digest.update(&bytes[..size]);
    }
    (digest.finish() == asset.sha).then_some(path)
}

fn install(queue: &Queue, assets: &[Asset], live: bool) -> Result<Vec<PathBuf>> {
    let total: u64 = assets.iter().map(|asset| asset.size).sum();
    let mut completed = 0;
    let mut paths = Vec::with_capacity(assets.len());
    for asset in assets {
        paths.push(download(queue, asset, |received| {
            let mut fields = if live {
                vec!["preparing".into()]
            } else {
                vec!["model".into(), "downloading".into()]
            };
            fields.extend([(completed + received).to_string(), total.to_string()]);
            emit("ready", &fields)
        })?);
        completed += asset.size;
    }
    Ok(paths)
}

fn download(
    queue: &Queue,
    asset: &Asset,
    mut report: impl FnMut(u64) -> Result<()>,
) -> Result<PathBuf> {
    if let Some(path) = cached(queue, asset) {
        return Ok(path);
    }
    let folder = if asset.name.ends_with(".wasm") {
        "web"
    } else {
        "models"
    };
    let url = format!(
        "https://raw.githubusercontent.com/dkaraush/tinyasr/{}/{folder}/{}",
        PIN.trim(),
        asset.name
    );
    let spec = Download::new(asset.id, url, asset.name, asset.sha, asset.size)
        .ok_or("Invalid TinyASR download")?
        .chunk_size(2 * 1024 * 1024);
    let mut progress = queue.enqueue(spec)?;
    if matches!(
        progress.state,
        State::Failed | State::Paused | State::Cancelled
    ) {
        progress = queue.resume(asset.id)?;
    }
    while progress.state == State::Queued {
        report(progress.received)?;
        progress = queue.advance(asset.id)?;
    }
    if progress.state != State::Complete {
        return Err(progress
            .error
            .unwrap_or_else(|| "Model download failed".into())
            .into());
    }
    cached(queue, asset).ok_or_else(|| "Local TinyASR cache failed digest verification".into())
}

fn decompress(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut child = Command::new("/usr/bin/gzip")
        .arg("-dc")
        .arg(path)
        .stdout(Stdio::piped())
        .spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .ok_or("gzip output unavailable")?
        .take(limit + 1)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > limit {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if !status.success() || bytes.len() as u64 > limit {
        return Err("Invalid compressed speech model".into());
    }
    Ok(bytes)
}

#[derive(Default)]
struct Transcript {
    committed: String,
    draft: String,
}
impl Transcript {
    fn publish(&mut self, events: Vec<Event>) -> Result<()> {
        for event in events {
            match event {
                Event::Commit(words) => {
                    self.draft.clear();
                    append(&mut self.committed, words);
                }
                Event::Partial { open, tail } => {
                    self.draft.clear();
                    append(&mut self.draft, open);
                    append(&mut self.draft, tail);
                }
                _ => continue,
            }
            emit(
                "ready",
                &["text".into(), self.committed.clone(), self.draft.clone()],
            )?;
        }
        Ok(())
    }
}
fn append(text: &mut String, words: Vec<Word>) {
    for word in words {
        if !word.join && !text.is_empty() {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}
fn emit(status: &str, fields: &[String]) -> Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{}", wire::packet(status, fields))?;
    out.flush()?;
    Ok(())
}

fn sample_frames(root: &Path, clip: &str) -> Result<Receiver<AudioFrame>> {
    if !matches!(clip, "en" | "fr" | "mixed") {
        return Err("Unknown audio sample".into());
    }
    let pcm = fs::read(root.join(format!("sample-{clip}.pcm")))?;
    if pcm.len() % 2 != 0 || pcm.len() > 2 * RATE * 30 {
        return Err("Invalid demo PCM".into());
    }
    let (writer, reader) = mpsc::sync_channel(BACKLOG_FRAMES);
    std::thread::spawn(move || {
        for frame in pcm.chunks(2 * FRAME) {
            let frame = frame
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]) as f32 / 32768.0)
                .collect();
            if writer.send(Ok(frame)).is_err() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
    Ok(reader)
}

fn audio_frames(rate: u32) -> Result<Receiver<AudioFrame>> {
    if !(16_000..=192_000).contains(&rate) {
        return Err("Unsupported microphone sample rate".into());
    }
    let (writer, reader) = mpsc::sync_channel(BACKLOG_FRAMES);
    std::thread::spawn(move || {
        if let Err(error) = microphone(rate, |frame| writer.try_send(Ok(frame)).is_ok()) {
            let _ = writer.send(Err(error.to_string()));
        }
    });
    Ok(reader)
}

fn microphone(rate: u32, mut write: impl FnMut(Vec<f32>) -> bool) -> Result<()> {
    let mut input = io::stdin().lock();
    let mut frame = [0; 4096];
    let mut remainder = Vec::with_capacity(4096);
    let mut width = 0_u32;
    let mut area = 0.0;
    let mut pcm = Vec::with_capacity(FRAME);
    loop {
        let count = input.read(&mut frame)?;
        if count == 0 {
            break;
        }
        remainder.extend_from_slice(&frame[..count]);
        let mut samples = remainder.chunks_exact(4);
        for sample in samples.by_ref() {
            let value = f32::from_le_bytes(sample.try_into().expect("f32 bytes"));
            let value = if value.is_finite() {
                value.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let used = (rate - width).min(16_000);
            area += value * used as f32;
            width += used;
            if width == rate {
                pcm.push(area / rate as f32);
                if pcm.len() == FRAME
                    && !write(std::mem::replace(&mut pcm, Vec::with_capacity(FRAME)))
                {
                    return Err("Live processing fell behind the audio capture".into());
                }
                width = 16_000 - used;
                area = value * width as f32;
            }
        }
        let left = samples.remainder().len();
        remainder.drain(..remainder.len() - left);
    }
    if !remainder.is_empty() {
        return Err("Incomplete audio sample".into());
    }
    if !pcm.is_empty() && !write(pcm) {
        return Err("Live processing fell behind the audio capture".into());
    }
    Ok(())
}
