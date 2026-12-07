use std::collections::BTreeMap;

use crate::{Bitmap, bitmap::Contours};

type Directory = BTreeMap<[u8; 4], Vec<u8>>;

pub(crate) struct Font {
    tables: Directory,
    pub(crate) cmap: BTreeMap<u32, u16>,
    units: u16,
    offsets: Vec<u32>,
    metrics: Vec<(u16, i16)>,
    data: Vec<u8>,
}

fn short(b: &[u8], pos: usize) -> Result<u16, String> {
    Ok(u16::from_be_bytes(
        b.get(pos..pos + 2)
            .ok_or("truncated font table")?
            .try_into()
            .unwrap(),
    ))
}

fn long(b: &[u8], pos: usize) -> Result<u32, String> {
    Ok(u32::from_be_bytes(
        b.get(pos..pos + 4)
            .ok_or("truncated font table")?
            .try_into()
            .unwrap(),
    ))
}

fn put(b: &mut [u8], pos: usize, val: u16) {
    b[pos..pos + 2].copy_from_slice(&val.to_be_bytes());
}
fn put32(b: &mut [u8], pos: usize, val: u32) {
    b[pos..pos + 4].copy_from_slice(&val.to_be_bytes());
}
fn push(b: &mut Vec<u8>, val: u16) {
    b.extend_from_slice(&val.to_be_bytes());
}
fn push32(b: &mut Vec<u8>, val: u32) {
    b.extend_from_slice(&val.to_be_bytes());
}

impl Font {
    pub(crate) fn new() -> Self {
        let units = 1024;
        let mut head = vec![0; 54];
        put32(&mut head, 0, 0x10000);
        put32(&mut head, 4, 0x10000);
        put32(&mut head, 12, 0x5f0f3cf5);
        put(&mut head, 18, units);
        put(&mut head, 46, 8);
        put(&mut head, 48, 2);
        let mut hhea = vec![0; 36];
        put32(&mut hhea, 0, 0x10000);
        put(&mut hhea, 4, 900);
        put(&mut hhea, 6, -180_i16 as u16);
        put(&mut hhea, 18, 1);
        let mut maxp = vec![0; 32];
        put32(&mut maxp, 0, 0x10000);
        put(&mut maxp, 14, 1);
        let mut os2 = vec![0; 96];
        for (offset, value) in [
            (0, 4),
            (2, units),
            (4, 400),
            (6, 5),
            (62, 0x40),
            (68, 900),
            (70, -180_i16 as u16),
            (74, 900),
            (76, 180),
            (86, 490),
            (88, 800),
        ] {
            put(&mut os2, offset, value);
        }
        os2[58..62].copy_from_slice(b"FFCR");
        Self {
            tables: BTreeMap::from([
                (*b"head", head),
                (*b"hhea", hhea),
                (*b"maxp", maxp),
                (*b"OS/2", os2),
            ]),
            cmap: BTreeMap::new(),
            units,
            offsets: vec![0, 0],
            metrics: vec![(units, 0)],
            data: Vec::new(),
        }
    }

    pub(crate) fn read(source: &[u8]) -> Result<Self, String> {
        if long(source, 0)? != 0x10000 {
            return Err("base font must be a static TrueType font with glyf outlines".into());
        }
        let mut tables = Directory::new();
        let count = short(source, 4)? as usize;
        if count == 0 || count > 128 {
            return Err("invalid sfnt table count".into());
        }
        for index in 0..count {
            let row = 12 + index * 16;
            let tag = source
                .get(row..row + 4)
                .ok_or("short sfnt directory")?
                .try_into()
                .unwrap();
            let at = long(source, row + 8)? as usize;
            let len = long(source, row + 12)? as usize;
            let table = source
                .get(at..)
                .and_then(|from| from.get(..len))
                .ok_or("sfnt table outside file")?;
            if tables.insert(tag, table.to_vec()).is_some() {
                return Err("duplicate sfnt table".into());
            }
        }
        if tables.contains_key(b"fvar") || tables.contains_key(b"gvar") {
            return Err("use a static instance of the variable TrueType font as the base".into());
        }
        let table = |tag: &[u8; 4]| {
            tables
                .get(tag)
                .ok_or_else(|| format!("missing {} table", String::from_utf8_lossy(tag)))
        };
        let head = table(b"head")?;
        let maxp = table(b"maxp")?;
        let hhea = table(b"hhea")?;
        if head.len() < 54 || maxp.len() < 32 || hhea.len() < 36 {
            return Err("invalid TrueType metrics".into());
        }
        let units = short(head, 18)?;
        let glyphs = short(maxp, 4)? as usize;
        let advances = short(hhea, 34)? as usize;
        if !(16..=16384).contains(&units) || advances == 0 || advances > glyphs {
            return Err("invalid TrueType font size or metrics".into());
        }
        let loca = table(b"loca")?;
        let data = table(b"glyf")?;
        let offsets = match short(head, 50)? {
            0 => (0..=glyphs)
                .map(|index| short(loca, index * 2).map(|v| u32::from(v) * 2))
                .collect::<Result<Vec<_>, _>>()?,
            1 => (0..=glyphs)
                .map(|index| long(loca, index * 4))
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err("invalid glyph location format".into()),
        };
        if offsets.windows(2).any(|w| w[0] > w[1]) || offsets[glyphs] as usize > data.len() {
            return Err("glyph offsets are invalid".into());
        }
        let data = data[..offsets[glyphs] as usize].to_vec();
        let hmtx = table(b"hmtx")?;
        let last = short(hmtx, (advances - 1) * 4)?;
        let mut metrics = Vec::with_capacity(glyphs);
        for g in 0..glyphs {
            metrics.push(if g < advances {
                (short(hmtx, g * 4)?, short(hmtx, g * 4 + 2)? as i16)
            } else {
                (last, short(hmtx, advances * 4 + (g - advances) * 2)? as i16)
            });
        }
        let cmap = read_cmap(table(b"cmap")?, glyphs)?;
        tables.remove(b"DSIG");
        Ok(Self {
            tables,
            cmap,
            units,
            offsets,
            metrics,
            data,
        })
    }

    pub(crate) fn append(
        &mut self,
        code: char,
        artwork: &Bitmap,
        infer_background: bool,
    ) -> Result<(), String> {
        if self.cmap.contains_key(&(code as u32)) || self.metrics.len() >= u16::MAX as usize {
            return Err("codepoint or glyph capacity exhausted".into());
        }
        let outline = artwork.outline(self.units, infer_background)?;
        let area = bounds(&outline);
        let glyph = encode_outline(&outline, area);
        let gid = self.metrics.len() as u16;
        self.cmap.insert(code as u32, gid);
        self.metrics.push((self.units, area[0]));
        self.data.extend(glyph);
        let padded = self.data.len().next_multiple_of(4);
        self.data.resize(padded, 0);
        self.offsets.push(self.data.len() as u32);
        let maxp = self.tables.get_mut(b"maxp").unwrap();
        for (index, value) in [
            (6, outline.iter().map(Vec::len).sum::<usize>() as u16),
            (8, outline.len() as u16),
        ] {
            let old = short(maxp, index)?;
            put(maxp, index, value.max(old));
        }
        let head = self.tables.get_mut(b"head").unwrap();
        for (index, coordinate) in area.into_iter().enumerate() {
            let offset = 36 + index * 2;
            let old = short(head, offset)? as i16;
            put(
                head,
                offset,
                (if index < 2 {
                    old.min(coordinate)
                } else {
                    old.max(coordinate)
                }) as u16,
            );
        }
        Ok(())
    }

    pub(crate) fn finish(mut self, family: &str, ps: &str) -> Result<Vec<u8>, String> {
        let original_names = self
            .tables
            .get(b"name")
            .map(Vec::as_slice)
            .unwrap_or_default();
        let naming = names(family, ps, original_names);
        let head = self.tables.get_mut(b"head").unwrap();
        put32(head, 8, 0);
        put(head, 50, 1);
        put(
            self.tables.get_mut(b"maxp").unwrap(),
            4,
            self.metrics.len() as u16,
        );
        let hhea = self.tables.get_mut(b"hhea").unwrap();
        let largest = self.metrics.iter().map(|metric| metric.0).max().unwrap();
        put(hhea, 10, largest);
        put(hhea, 34, self.metrics.len() as u16);
        if let Some(os2) = self.tables.get_mut(b"OS/2").filter(|os2| os2.len() >= 78) {
            put(
                os2,
                64,
                self.cmap
                    .keys()
                    .next()
                    .copied()
                    .unwrap_or_default()
                    .min(0xffff) as u16,
            );
            put(
                os2,
                66,
                self.cmap
                    .keys()
                    .next_back()
                    .copied()
                    .unwrap_or_default()
                    .min(0xffff) as u16,
            );
        }
        let mut post = vec![0; 32];
        put32(&mut post, 0, 0x30000);
        self.tables.extend([
            (*b"glyf", self.data),
            (
                *b"loca",
                self.offsets
                    .into_iter()
                    .flat_map(u32::to_be_bytes)
                    .collect(),
            ),
            (
                *b"hmtx",
                self.metrics
                    .into_iter()
                    .flat_map(|(advance, bearing)| [advance, bearing as u16])
                    .flat_map(u16::to_be_bytes)
                    .collect(),
            ),
            (*b"cmap", write_cmap(&self.cmap)),
            (*b"name", naming),
            (*b"post", post),
        ]);
        let mut out = vec![0; 12 + self.tables.len() * 16];
        put32(&mut out, 0, 0x10000);
        let count = self.tables.len() as u16;
        let pow = 1 << count.ilog2();
        put(&mut out, 4, count);
        put(&mut out, 6, pow * 16);
        put(&mut out, 8, count.ilog2() as u16);
        put(&mut out, 10, (count - pow) * 16);
        let mut head_offset = 0;
        for (index, (tag, table)) in self.tables.into_iter().enumerate() {
            let body = out.len();
            let entry = 12 + index * 16;
            if tag == *b"head" {
                head_offset = body;
            }
            out[entry..entry + 4].copy_from_slice(&tag);
            put32(&mut out, entry + 4, sum(&table));
            put32(&mut out, entry + 8, body as u32);
            put32(&mut out, entry + 12, table.len() as u32);
            out.extend(table);
            out.resize(out.len().next_multiple_of(4), 0);
        }
        let adjustment = 0xb1b0_afba_u32.wrapping_sub(sum(&out));
        put32(&mut out, head_offset + 8, adjustment);
        Ok(out)
    }
}

fn sum(bytes: &[u8]) -> u32 {
    let (full, partial) = bytes.as_chunks::<4>();
    let mut last = [0; 4];
    last[..partial.len()].copy_from_slice(partial);
    full.iter()
        .copied()
        .map(u32::from_be_bytes)
        .fold(u32::from_be_bytes(last), u32::wrapping_add)
}

fn bounds(paths: &Contours) -> [i16; 4] {
    paths.iter().flatten().fold(
        [i16::MAX, i16::MAX, i16::MIN, i16::MIN],
        |[l, b, r, t], &(x, y)| [l.min(x), b.min(y), r.max(x), t.max(y)],
    )
}

fn encode_outline(contours: &Contours, area: [i16; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    push(&mut out, contours.len() as u16);
    for coordinate in area {
        push(&mut out, coordinate as u16);
    }
    let mut last = 0;
    for contour in contours {
        last += contour.len();
        push(&mut out, (last - 1) as u16);
    }
    push(&mut out, 0);
    out.extend(std::iter::repeat_n(1, last));
    for select in [|(x, _): (i16, i16)| x, |(_, y): (i16, i16)| y] {
        let mut prev = 0i16;
        for &point in contours.iter().flatten() {
            let current = select(point);
            push(&mut out, current.wrapping_sub(prev) as u16);
            prev = current;
        }
    }
    out
}

fn names(family: &str, ps: &str, original: &[u8]) -> Vec<u8> {
    let mut values = BTreeMap::from([
        (1, family.to_string()),
        (2, "Regular".into()),
        (3, format!("FFCrate;{ps}")),
        (4, family.into()),
        (5, "Version 1.000".into()),
        (6, ps.into()),
        (16, family.into()),
        (17, "Regular".into()),
    ]);
    // Retain the base font's English Unicode attribution and license records.
    if let (Ok(count), Ok(base)) = (short(original, 2), short(original, 4)) {
        for i in 0..count.min(128) as usize {
            let at = 6 + i * 12;
            if let (
                Ok(3),
                Ok(0x409),
                Ok(id @ (0 | 7 | 8 | 9 | 11 | 12 | 13 | 14)),
                Ok(len),
                Ok(offset),
            ) = (
                short(original, at),
                short(original, at + 4),
                short(original, at + 6),
                short(original, at + 8),
                short(original, at + 10),
            ) && let Some(bytes) = original
                .get(base as usize + offset as usize..)
                .and_then(|start| start.get(..len.min(4096) as usize))
            {
                values.insert(
                    id,
                    String::from_utf16_lossy(
                        &bytes
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .copied()
                            .map(u16::from_be_bytes)
                            .collect::<Vec<_>>(),
                    ),
                );
            }
        }
    }
    let mut out = vec![0; 6];
    put(&mut out, 2, values.len() as u16);
    put(&mut out, 4, (6 + values.len() * 12) as u16);
    let mut strings = Vec::new();
    for (id, value) in values {
        let string: Vec<u8> = value.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for val in [3, 1, 0x409, id, string.len() as u16, strings.len() as u16] {
            push(&mut out, val);
        }
        strings.extend(string);
    }
    out.extend(strings);
    out
}

fn write_cmap(cmap: &BTreeMap<u32, u16>) -> Vec<u8> {
    let mut groups: Vec<(u32, u32, u16)> = Vec::new();
    for (&code, &gid) in cmap {
        if let Some((first, last, start)) = groups.last_mut()
            && *last + 1 == code
            && u32::from(*start) + code - *first == u32::from(gid)
        {
            *last = code;
        } else {
            groups.push((code, code, gid));
        }
    }
    let mut bmp: Vec<_> = groups
        .iter()
        .filter(|(first, _, _)| *first < 0xffff)
        .map(|&(first, last, gid)| (first as u16, last.min(0xfffe) as u16, gid))
        .collect();
    bmp.push((0xffff, 0xffff, 0));
    let mut format4 = Vec::new();
    if bmp.len() <= 8189 {
        let count = bmp.len() as u16;
        let pow = 1 << count.ilog2();
        for word in [
            4,
            16 + count * 8,
            0,
            count * 2,
            pow * 2,
            count.ilog2() as u16,
            (count - pow) * 2,
        ] {
            push(&mut format4, word);
        }
        for &(_, last, _) in &bmp {
            push(&mut format4, last);
        }
        push(&mut format4, 0);
        for &(first, _, _) in &bmp {
            push(&mut format4, first);
        }
        for &(first, _, gid) in &bmp {
            push(&mut format4, gid.wrapping_sub(first));
        }
        format4.resize(format4.len() + usize::from(count) * 2, 0);
    }
    let entries = if format4.is_empty() { 1 } else { 2 };
    let mut out = vec![0; 4];
    put(&mut out, 2, entries);
    if entries == 2 {
        push(&mut out, 3);
        push(&mut out, 1);
        push32(&mut out, 20);
    }
    push(&mut out, 3);
    push(&mut out, 10);
    push32(&mut out, 4 + u32::from(entries) * 8 + format4.len() as u32);
    out.extend(format4);
    push(&mut out, 12);
    push(&mut out, 0);
    push32(&mut out, 16 + groups.len() as u32 * 12);
    push32(&mut out, 0);
    push32(&mut out, groups.len() as u32);
    for (start, end, gid) in groups {
        push32(&mut out, start);
        push32(&mut out, end);
        push32(&mut out, u32::from(gid));
    }
    out
}

fn read_cmap(data: &[u8], glyphs: usize) -> Result<BTreeMap<u32, u16>, String> {
    let mut slots = Vec::new();
    for index in 0..short(data, 2)? as usize {
        let at = 4 + index * 8;
        let platform = short(data, at)?;
        let encoding = short(data, at + 2)?;
        if platform != 0 && !(platform == 3 && matches!(encoding, 1 | 10)) {
            continue;
        }
        let offset = long(data, at + 4)? as usize;
        let format = short(data, offset)?;
        if matches!(format, 4 | 12) {
            slots.push((format, offset));
        }
    }
    if slots.is_empty() {
        return Err("base font needs a Unicode cmap format 4 or 12".into());
    }
    slots.sort_unstable();
    slots.dedup();
    let mut out = BTreeMap::new();
    for (format, offset) in slots {
        let length = if format == 4 {
            short(data, offset + 2)? as usize
        } else {
            long(data, offset + 4)? as usize
        };
        let map = data
            .get(offset..)
            .and_then(|map| map.get(..length))
            .ok_or("invalid cmap length")?;
        if format == 12 {
            let mut end_code = None;
            let count = long(map, 12)? as usize;
            for i in 0..count {
                let at = 16 + i * 12;
                let start = long(map, at)?;
                let end = long(map, at + 4)?;
                let gid = long(map, at + 8)?;
                if end > 0x10ffff
                    || start > end
                    || end_code.is_some_and(|point| start <= point)
                    || gid
                        .checked_add(end - start)
                        .is_none_or(|n| n >= glyphs as u32)
                {
                    return Err("invalid Unicode cmap group".into());
                }
                end_code = Some(end);
                for code in start..=end {
                    let g = (gid + code - start) as u16;
                    if g != 0 {
                        out.insert(code, g);
                    }
                }
            }
        } else {
            let count = short(map, 6)? as usize / 2;
            let mut end_code = None;
            for i in 0..count {
                let end = short(map, 14 + i * 2)?;
                let start = short(map, 16 + count * 2 + i * 2)?;
                let delta = short(map, 16 + count * 4 + i * 2)?;
                let from = 16 + count * 6 + i * 2;
                let range = short(map, from)?;
                if start > end || end_code.is_some_and(|point| start <= point) {
                    return Err("invalid BMP cmap segment".into());
                }
                end_code = Some(end);
                for code in start..=end {
                    let value = if range == 0 {
                        code
                    } else {
                        short(
                            map,
                            from + usize::from(range) + 2 * usize::from(code - start),
                        )?
                    };
                    if range != 0 && value == 0 {
                        continue;
                    }
                    let gid = value.wrapping_add(delta);
                    if gid > 0 && (gid as usize) < glyphs {
                        out.insert(u32::from(code), gid);
                    }
                }
            }
        }
    }
    Ok(out)
}
