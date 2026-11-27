// SPDX-License-Identifier: GPL-3.0-only
// Based on EmblemWeave (c) 2026 XiON, commit c48c9400ba1d445a9e772f6622d23d058a404913.
// Modified by etree, 2026-11. See NOTICE.md for the list of changes.

//! Fortune's Weave save slots: reading, editing and writing one slot file
//! (`Auto`, `Chapter_Ism_0_3`, ...).
//!
//! The container, as the game writes it:
//!
//! ```text
//! 0x000 u32 0xCDEFBCDD
//! 0x004 u32 length of the header checksum window (0xE0)
//! 0x008 u32 FNV-1a 32 over file[0x1F .. 0x1F + window]
//! 0x100 u32 file length - 0x104
//! 0x104 u32 0xCDEFBCDD
//! 0x108 u32 length of the zstd frame
//! 0x10C u32 FNV-1 32 over the decompressed payload
//! 0x110 u32 3 (zstd)
//! 0x124     zstd frame to the end of the file
//! ```
//!
//! The payload is the game's object tree. Its first u32 points (pointers are
//! `(v & 0xFFFFFF) - 32`) at a table of `(FNV-1 32 of the block name, pointer
//! to the block)` pairs; each block starts with a pointer to its end.
//! Game ids (people, classes, items) are stored as the low 32 bits of the
//! FNV-1 64 hash of their id string, such as `PID_カイ`. The strings come from
//! the player's own game data, so nothing of the game is shipped here.
//!
//! When EmblemWeave writes a slot it stores the payload in raw (uncompressed)
//! zstd blocks: a valid zstd frame that any decoder reads, so no compressor
//! is needed. The first time a slot is written, the untouched original is kept
//! beside it as `<slot>.orig`.




use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAGIC: u32 = 0xCDEF_BCDD;
const HDR_FNV_START: usize = 0x1F;
const HDR_FNV_LEN: usize = 0xE0;
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// The game's account save buffer is 64 MiB. A slot whose payload is larger
/// than that could never load in the game, so the native check rejects it.
const NATIVE_SAVE_CAPACITY: usize = 64 * 1024 * 1024;

pub fn fnv1a32(data: &[u8]) -> u32 {
    data.iter().fold(0x811C_9DC5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
}

pub fn fnv1_32(data: &[u8]) -> u32 {
    data.iter().fold(0x811C_9DC5u32, |h, &b| h.wrapping_mul(0x0100_0193) ^ b as u32)
}

pub fn fnv1_64(data: &[u8]) -> u64 {
    data.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &b| h.wrapping_mul(0x0000_0100_0000_01B3) ^ b as u64)
}

/// How the save stores a game id string.
pub fn id_hash(id: &str) -> u32 {
    fnv1_64(id.as_bytes()) as u32
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap()))
}

fn ptr(v: u32) -> usize {
    ((v & 0x00FF_FFFF) as usize).wrapping_sub(32)
}

/// Named blocks of the payload, by the FNV-1 32 of their name.
pub const BLOCK_NAMES: [&str; 20] = [
    "Header", "GameSound", "GameSchedule", "GameUserData", "HubData", "GmapSpotMgr", "GmapTroopMgr", "GameGmapData",
    "GameRestartData", "SubquestData", "SideStoryData", "Calendar", "RecommendData", "Random", "UnitPool", "RidePool",
    "LegionPool", "Transporter", "HubSeq", "Data",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub name: String,
    pub start: usize,
    pub end: usize,
}

/// One row of the fixed convoy store: the quantity and item tag/id offsets are
/// relative to the convoy itself. An empty row has `item_at == 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConvoySlot {
    pub qty_at: usize,
    pub tag_at: usize,
    pub item_at: usize,
}

/// The convoy block as ReWeaver and fefw-editor describe it: a count and a
/// fixed row of `[u16 quantity][item tag, id]` entries. Stackable items keep
/// their quantity here; gear uses one row per copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Convoy {
    pub at: usize,
    pub count: usize,
    pub slots: Vec<ConvoySlot>,
}

impl Convoy {
    /// A byte pattern that finds this convoy in the game's memory. It starts at
    /// the convoy pointer (which tells this `Transporter` copy apart from the
    /// restart and reliquary copies), keeps the row count and empty rows exact,
    /// and leaves the first filled row's quantity wild so a later pickup still
    /// matches. `None` when the convoy holds no items yet.
    pub fn pattern(&self, payload: &[u8]) -> Option<Vec<Option<u8>>> {
        let first = self.slots.iter().position(|s| s.item_at != 0)?;
        let end = self.slots[first].qty_at.checked_add(7)?;
        if self.at.checked_add(end)? > payload.len() {
            return None;
        }
        let mut out = Vec::with_capacity(end);
        for o in 0..end {
            if o >= self.slots[first].qty_at && o < self.slots[first].qty_at + 2 {
                out.push(None);
            } else {
                out.push(Some(payload[self.at + o]));
            }
        }
        Some(out)
    }
}

fn convoy_at(payload: &[u8], at: usize, end: usize, count: usize) -> Option<Convoy> {
    let mut i = at.checked_add(7)?;
    let mut slots = Vec::with_capacity(count);
    for _ in 0..count {
        if i + 2 > end {
            return None;
        }
        let qty_at = i - at;
        let qty = u16::from_le_bytes([payload[i], payload[i + 1]]);
        i += 2;
        let (tag_at, item_at) = if qty == 0 {
            (0, 0)
        } else {
            let tag = *payload.get(i)?;
            let size = match tag {
                0x41 => 5,
                0x61 => 13,
                _ => return None,
            };
            if i + size > end {
                return None;
            }
            (i - at, i + 1 - at)
        };
        slots.push(ConvoySlot { qty_at, tag_at, item_at });
        i += if qty == 0 { 0 } else if payload[tag_at + at] == 0x61 { 13 } else { 5 };
    }
    // The node ends with at most three alignment bytes after the last row.
    (i <= end && end - i < 4).then_some(Convoy { at, count, slots })
}


#[derive(Debug,Clone)]
pub struct Slot { pub payload: Vec<u8> }
impl Slot {
pub fn open(path:&Path)->Result<Self,String>{ let raw=std::fs::read(path).map_err(|e|e.to_string())?; Self::from_bytes(path,raw) }
pub fn from_bytes(_path:&Path,raw:Vec<u8>)->Result<Self,String>{ if raw.len()<0x124||u32_at(&raw,0)!=Some(MAGIC){return Err("not a Fortunes Weave save".into());} let at=raw.windows(4).position(|w|w==ZSTD_MAGIC).ok_or("no zstd frame")?; let decoder=ruzstd::StreamingDecoder::new(std::io::Cursor::new(&raw[at..])).map_err(|e|e.to_string())?; let mut payload=Vec::new(); decoder.take((NATIVE_SAVE_CAPACITY+1) as u64).read_to_end(&mut payload).map_err(|e|e.to_string())?;if payload.len()>NATIVE_SAVE_CAPACITY{return Err("save exceeds 64 MiB".into());} Ok(Self{payload}) }
pub fn blocks(&self) -> Vec<Block> {
        let p = &self.payload;
        let Some(table) = u32_at(p, 0).map(ptr) else { return Vec::new() };
        if table == 0 || table >= p.len() {
            return Vec::new();
        }
        let names: HashMap<u32, &str> = BLOCK_NAMES.iter().map(|n| (fnv1_32(n.as_bytes()), *n)).collect();
        let mut out = Vec::new();
        let mut i = table;
        while i + 8 <= p.len() {
            let (h, s) = (u32_at(p, i).unwrap(), ptr(u32_at(p, i + 4).unwrap()));
            if (4..p.len().saturating_sub(4)).contains(&s) {
                let e = ptr(u32_at(p, s).unwrap());
                if s < e && e <= p.len() {
                    out.push(Block { name: names.get(&h).map(|n| n.to_string()).unwrap_or(format!("#{h:08X}")), start: s, end: e });
                }
            }
            i += 8;
        }
        out.sort_by_key(|b| b.start);
        out
    }
pub fn block(&self, name: &str) -> Option<Block> {
        self.blocks().into_iter().find(|b| b.name == name)
    }
pub fn convoy(&self) -> Option<Convoy> {
        let b = self.block("Transporter")?;
        let p = &self.payload;
        let end = b.end.min(p.len());
        let mut at = b.start;
        while at + 7 <= end {
            if p[at + 4] == 1 {
                let count = u16::from_le_bytes([p[at + 5], p[at + 6]]) as usize;
                if (16..=4096).contains(&count) {
                    if let Some(c) = convoy_at(p, at, end, count) {
                        return Some(c);
                    }
                }
            }
            at += 1;
        }
        None
    }
pub fn game_clock(&self) -> Option<[u8; 7]> {
        let b = self.block("GameSchedule")?;
        let p = &self.payload;
        if b.end - b.start != 24 || p.get(b.start + 4) != Some(&1) || b.start + 12 > p.len() {
            return None;
        }
        let mut clock = [0u8; 7];
        clock.copy_from_slice(&p[b.start + 5..b.start + 12]);
        let year = u16::from_le_bytes([clock[0], clock[1]]);
        if !(1000..=3000).contains(&year)
            || !(1..=12).contains(&clock[2])
            || !(1..=31).contains(&clock[3])
            || clock[4] >= 24
            || clock[5] >= 60
            || clock[6] >= 60
        {
            return None;
        }
        Some(clock)
    }
}

pub fn raw_zstd_frame(data: &[u8]) -> Vec<u8> {
    let mut out = ZSTD_MAGIC.to_vec();
    // Single segment, 4-byte content size, no checksum, no dictionary.
    out.push(0b1010_0000);
    out.extend((data.len() as u32).to_le_bytes());
    const MAX: usize = 128 * 1024;
    let mut chunks = data.chunks(MAX).peekable();
    if data.is_empty() {
        out.extend([1, 0, 0]);
    }
    while let Some(c) = chunks.next() {
        let last = chunks.peek().is_none() as u32;
        let h = last | ((c.len() as u32) << 3);
        out.extend(&h.to_le_bytes()[..3]);
        out.extend(c);
    }
    out
}
#[cfg(test)]mod standalone_tests{
 use super::*;
 fn fixture()->Vec<u8>{let mut p=vec![0u8;256];p[..4].copy_from_slice(&96u32.to_le_bytes());
 for(at,name,start,end)in[(64,"GameSchedule",128u32,152u32),(72,"Transporter",160u32,208u32)]{p[at..at+4].copy_from_slice(&fnv1_32(name.as_bytes()).to_le_bytes());p[at+4..at+8].copy_from_slice(&(start+32).to_le_bytes());p[start as usize..start as usize+4].copy_from_slice(&(end+32).to_le_bytes());}
 p[132]=1;p[133..140].copy_from_slice(&[0xe8,7,6,15,12,30,45]);
 p[164..168].copy_from_slice(&240u32.to_le_bytes());p[168]=1;p[169..171].copy_from_slice(&16u16.to_le_bytes());p[171..173].copy_from_slice(&3u16.to_le_bytes());p[173]=0x41;p[174..178].copy_from_slice(&0x11223344u32.to_le_bytes());p}
 #[test]fn reads_save_clock_and_convoy_without_writing(){let payload=fixture();let mut raw=vec![0u8;0x124];raw[..4].copy_from_slice(&MAGIC.to_le_bytes());raw.extend(raw_zstd_frame(&payload));let slot=Slot::from_bytes(Path::new("synthetic"),raw).unwrap();assert_eq!(slot.payload,payload);assert_eq!(slot.game_clock(),Some([0xe8,7,6,15,12,30,45]));let convoy=slot.convoy().unwrap();assert_eq!(convoy.at,164);assert_eq!(convoy.count,16);let pattern=convoy.pattern(&slot.payload).unwrap();assert_eq!(pattern[7],None);assert_eq!(pattern[8],None);}
 #[test]fn rejects_invalid_clock_and_container(){let mut p=fixture();p[135]=13;assert!(Slot{payload:p}.game_clock().is_none());assert!(Slot::from_bytes(Path::new("bad"),vec![0;0x124]).is_err());}
}
