#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mood {
    Focus,
    Unwind,
}

impl Mood {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus",
            Self::Unwind => "Unwind",
        }
    }
}

pub(crate) struct Track {
    pub(crate) id: u64,
    pub(crate) slug: &'static str,
    pub(crate) title: &'static str,
    pub(crate) artist: &'static str,
    pub(crate) mood: Mood,
    pub(crate) seconds: u64,
    pub(crate) description: &'static str,
    pub(crate) art_description: &'static str,
}

// docs:catalogue
pub(crate) const TRACKS: [Track; 3] = [
    Track {
        id: 1,
        slug: "relay",
        title: "Relay at Dusk",
        artist: "Signal Atlas",
        mood: Mood::Focus,
        seconds: 18,
        description: "Slow pulses from the edge of the desert.",
        art_description: "A radio telescope against a copper desert sunset",
    },
    Track {
        id: 2,
        slug: "glass",
        title: "Glass Tide",
        artist: "Low Current",
        mood: Mood::Unwind,
        seconds: 16,
        description: "Soft keys and a slow current for the end of the day.",
        art_description: "A green glass slab standing in still ocean water",
    },
    Track {
        id: 3,
        slug: "blue",
        title: "Blue Hour",
        artist: "Last Platform",
        mood: Mood::Focus,
        seconds: 20,
        description: "A steady arpeggio under the lights of an empty bridge.",
        art_description: "A blue footbridge lit by amber lamps in fog",
    },
];
// docs:end

pub(crate) fn by_id(id: u64) -> Option<&'static Track> {
    TRACKS.iter().find(|track| track.id == id)
}

pub(crate) fn by_slug(slug: &str) -> Option<&'static Track> {
    TRACKS.iter().find(|track| track.slug == slug)
}

pub(crate) fn adjacent(id: u64, step: i32) -> &'static Track {
    let index = TRACKS.iter().position(|track| track.id == id).unwrap_or(0);
    &TRACKS[(index as i32 + step).rem_euclid(TRACKS.len() as i32) as usize]
}
