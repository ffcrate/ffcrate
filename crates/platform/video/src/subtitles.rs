use alloc::{string::String, vec::Vec};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleError {
    Header,
    TooLarge,
    Timestamp,
    Cue,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Subtitles(Vec<Cue>);

impl Subtitles {
    /// Read cue text and timing from WebVTT. The resulting text is inert and
    /// may be passed to a native label with the same playback position.
    pub fn web_vtt(contents: &str) -> Result<Self, SubtitleError> {
        if contents.len() > 2 * 1024 * 1024 {
            return Err(SubtitleError::TooLarge);
        }
        let normalized = contents
            .trim_start_matches('\u{feff}')
            .replace("\r\n", "\n")
            .replace('\r', "\n");
        let mut lines = normalized.lines().peekable();
        let header = lines.next().ok_or(SubtitleError::Header)?;
        if header.split_whitespace().next() != Some("WEBVTT") {
            return Err(SubtitleError::Header);
        }
        while lines.peek().is_some_and(|line| !line.trim().is_empty()) {
            lines.next();
        }
        let mut cues = Vec::new();
        while let Some(first) = lines.find(|line| !line.trim().is_empty()) {
            if matches!(
                first.split_whitespace().next(),
                Some("NOTE" | "STYLE" | "REGION")
            ) {
                while lines.peek().is_some_and(|line| !line.trim().is_empty()) {
                    lines.next();
                }
                continue;
            }
            let timing = if first.contains("-->") {
                first
            } else {
                lines.next().ok_or(SubtitleError::Cue)?
            };
            let (start, remaining) = timing.split_once("-->").ok_or(SubtitleError::Cue)?;
            let end = remaining
                .split_whitespace()
                .next()
                .ok_or(SubtitleError::Timestamp)?;
            let start_ms = timestamp(start.trim()).ok_or(SubtitleError::Timestamp)?;
            let end_ms = timestamp(end)
                .filter(|end| *end > start_ms)
                .ok_or(SubtitleError::Timestamp)?;
            let mut text = String::new();
            while lines.peek().is_some_and(|line| !line.trim().is_empty()) {
                if !text.is_empty() {
                    text.push('\n');
                }
                visible_text(lines.next().unwrap(), &mut text);
            }
            if text.is_empty() {
                return Err(SubtitleError::Cue);
            }
            cues.push(Cue {
                start_ms,
                end_ms,
                text,
            });
        }
        cues.sort_by_key(|cue| (cue.start_ms, cue.end_ms));
        Ok(Self(cues))
    }

    pub fn cues(&self) -> &[Cue] {
        &self.0
    }

    pub fn active_at(&self, ms: u64) -> impl Iterator<Item = &Cue> {
        self.0[..self.0.partition_point(|cue| cue.start_ms <= ms)]
            .iter()
            .filter(move |cue| cue.end_ms > ms)
    }
}

fn timestamp(value: &str) -> Option<u64> {
    let (time, fraction) = value.split_once('.')?;
    if fraction.len() != 3 || !fraction.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut parts = time.rsplit(':');
    let minute_second = |part: &str| {
        (part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<u64>().ok().filter(|value| *value < 60))
            .flatten()
    };
    let seconds = minute_second(parts.next()?)?;
    let minutes = minute_second(parts.next()?)?;
    let hours = match parts.next() {
        None => 0,
        Some(part) if part.len() >= 2 && part.bytes().all(|byte| byte.is_ascii_digit()) => {
            part.parse::<u64>().ok()?
        }
        _ => return None,
    };
    if parts.next().is_some() {
        return None;
    }
    hours
        .checked_mul(3_600_000)?
        .checked_add(minutes * 60_000 + seconds * 1000 + fraction.parse::<u64>().ok()?)
}

fn visible_text(mut source: &str, result: &mut String) {
    while let Some(character) = source.chars().next() {
        if character == '<'
            && let Some((_, rest)) = source.split_once('>')
        {
            source = rest;
            continue;
        }
        if character == '&'
            && let Some(end) = source
                .get(..source.len().min(8))
                .and_then(|part| part.find(';'))
        {
            let entity = match &source[..=end] {
                "&amp;" => Some('&'),
                "&lt;" => Some('<'),
                "&gt;" => Some('>'),
                "&nbsp;" => Some('\u{a0}'),
                "&lrm;" => Some('\u{200e}'),
                "&rlm;" => Some('\u{200f}'),
                _ => None,
            };
            if let Some(entity) = entity {
                result.push(entity);
                source = &source[end + 1..];
                continue;
            }
        }
        result.push(character);
        source = &source[character.len_utf8()..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_overlapping_cues_and_presentation_boundaries() {
        let track = Subtitles::web_vtt("\u{feff}WEBVTT\r\n\r\nNOTE skip\r\ncomments\r\n\r\none\r\n00:01.000 --> 00:03.200 line:0\r\n<b>Hi &amp; welcome</b>\r\n\r\n00:02.500 --> 00:04.000\r\nNext\r\n").unwrap();
        assert_eq!(
            track
                .active_at(2500)
                .map(|cue| cue.text.as_str())
                .collect::<Vec<_>>(),
            ["Hi & welcome", "Next"]
        );
        assert_eq!(track.active_at(3200).count(), 1);
        assert_eq!(track.active_at(4000).count(), 0);
        assert_eq!(
            Subtitles::web_vtt("WEBVTT\n\n00:79.000 --> 00:02.000\na"),
            Err(SubtitleError::Timestamp)
        );
    }
}
