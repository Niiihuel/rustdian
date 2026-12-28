//! GPUI has no `letter-spacing`: writes a copy of a font with it in the advances and another family name.
//! rustc -O --edition 2024 -o /tmp/track tools/fonts/track.rs
//! /tmp/track assets/fonts/inter/Inter-Bold.ttf assets/fonts/inter/Inter-Title.ttf "Rustdian Title" -0.015
use std::collections::BTreeMap;

fn u16_at(data: &[u8], at: usize) -> usize {
    u16::from_be_bytes([data[at], data[at + 1]]) as usize
}

fn u32_at(data: &[u8], at: usize) -> usize {
    u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize
}

fn sum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum: u32, part| {
        let mut word = [0; 4];
        word[..part.len()].copy_from_slice(part);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// The name table with another family (1 and 16), full (4) and PostScript (6) name.
fn rename(old: &[u8], family: &str) -> Vec<u8> {
    let (count, storage) = (u16_at(old, 2), u16_at(old, 4));
    let mut records = Vec::new();
    let mut strings = Vec::new();
    for at in (0..count).map(|index| 6 + index * 12) {
        let id = u16_at(old, at + 6);
        let wide = u16_at(old, at) != 1;
        let text = match id {
            1 | 4 | 16 => Some(family.to_owned()),
            6 => Some(family.replace(' ', "")),
            _ => None,
        };
        let bytes = match text {
            Some(text) if wide => text.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            Some(text) => text.into_bytes(),
            None => old[storage + u16_at(old, at + 10)..][..u16_at(old, at + 8)].to_vec(),
        };
        records.extend_from_slice(&old[at..at + 8]);
        records.extend((bytes.len() as u16).to_be_bytes());
        records.extend((strings.len() as u16).to_be_bytes());
        strings.extend(bytes);
    }
    let mut out = vec![0, 0];
    out.extend((count as u16).to_be_bytes());
    out.extend((6 + records.len() as u16).to_be_bytes());
    out.extend(records);
    out.extend(strings);
    out
}

fn main() {
    let [_, from, to, family, spacing] = &std::env::args().collect::<Vec<_>>()[..] else {
        panic!("track <from.ttf> <to.ttf> <family> <spacing in em>");
    };
    let font = std::fs::read(from).unwrap();
    let mut tables: BTreeMap<[u8; 4], Vec<u8>> = (0..u16_at(&font, 4))
        .map(|index| 12 + index * 16)
        .map(|at| (font[at..at + 4].try_into().unwrap(), font[u32_at(&font, at + 8)..][..u32_at(&font, at + 12)].to_vec()))
        .collect();
    let units = u16_at(&tables[b"head"], 18) as f32;
    let shift = (spacing.parse::<f32>().unwrap() * units).round() as i32;
    let metrics = u16_at(&tables[b"hhea"], 34);
    let widths = tables.get_mut(b"hmtx").unwrap();
    for at in (0..metrics).map(|glyph| glyph * 4) {
        let width = u16_at(widths, at) as i32;
        if width > 0 {
            widths[at..at + 2].copy_from_slice(&((width + shift).max(0) as u16).to_be_bytes());
        }
    }
    let names = rename(&tables[b"name"], family);
    tables.insert(*b"name", names);
    tables.get_mut(b"head").unwrap()[8..12].fill(0);

    let mut out = font[..12].to_vec();
    let mut at = 12 + tables.len() * 16;
    for (tag, data) in &tables {
        out.extend(tag);
        out.extend(sum(data).to_be_bytes());
        out.extend((at as u32).to_be_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        at += data.len().next_multiple_of(4);
    }
    let mut head = 0;
    for (tag, data) in &tables {
        if tag == b"head" {
            head = out.len();
        }
        out.extend(data);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    let adjust = 0xB1B0_AFBA_u32.wrapping_sub(sum(&out));
    out[head + 8..head + 12].copy_from_slice(&adjust.to_be_bytes());
    std::fs::write(to, out).unwrap();
}
