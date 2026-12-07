#[path = "entity_data.rs"]
mod data;

pub(crate) fn named(source: &str, attribute: bool) -> Option<(usize, &'static str)> {
    let tail = source.as_bytes();
    let length = tail
        .iter()
        .take(32)
        .take_while(|b| b.is_ascii_alphanumeric())
        .count();
    let length = length + usize::from(tail.get(length) == Some(&b';'));
    (1..=length).rev().find_map(|end| {
        let name = &source[..end];
        if attribute
            && !name.ends_with(';')
            && tail
                .get(end)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'=')
        {
            return None;
        }
        let index = data::ENTITIES
            .binary_search_by_key(&name, |(key, _)| *key)
            .ok()?;
        Some((end, data::ENTITIES[index].1))
    })
}
