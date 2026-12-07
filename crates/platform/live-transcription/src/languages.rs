/// A language or writing variant in the TinyASR development catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TinyAsrLanguage {
    pub locale: &'static str,
    pub name: &'static str,
    pub native_name: &'static str,
    /// Language or variant identifier understood by TinyASR.
    pub model_locale: &'static str,
    /// TinyLID class that maps to this entry. Dialect and script variants can be selected explicitly.
    pub detector_class: Option<&'static str>,
    pub asset: &'static str,
}

/// Languages and writing variants offered by the pinned TinyASR models.
pub fn tinyasr_languages() -> impl Iterator<Item = TinyAsrLanguage> {
    include_str!("languages.tsv").lines().map(|line| {
        let mut fields = line.split('\t');
        let mut field = || fields.next().expect("validated TinyASR language catalogue");
        let locale = field();
        let model_locale = field();
        let class = field();
        TinyAsrLanguage {
            locale,
            model_locale,
            detector_class: (!class.is_empty()).then_some(class),
            asset: field(),
            name: field(),
            native_name: field(),
        }
    })
}

/// Resolve an exact writing variant or the default recognizer for a regional locale.
pub fn tinyasr_language(tag: &str) -> Option<TinyAsrLanguage> {
    let base = tag.split('-').next()?;
    tinyasr_languages()
        .find(|lang| {
            lang.locale.eq_ignore_ascii_case(tag) || lang.model_locale.eq_ignore_ascii_case(tag)
        })
        .or_else(|| {
            tinyasr_languages().find(|lang| {
                lang.locale
                    .split('-')
                    .next()
                    .is_some_and(|code| code.eq_ignore_ascii_case(base))
                    && lang.detector_class.is_some()
            })
        })
}
