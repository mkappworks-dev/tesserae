//! The coarse Chunks nothing changed reaches, kept on disk beside a World (ADR-0040).
//!
//! A [`Store`] is a folder holding a key file and one append-only pack per level. A record is a
//! Chunk's coordinate, its length and [`encode_compressed`]'s bytes. Every failure is a miss: the
//! caller generates the Chunk, as if there were no cache.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;

use crate::chunk::Packed;
use crate::{CHUNK_VOLUME, Chunk, SeamOpenings, Voxel};

const UNIFORM: u8 = 0;
const INDEXED: u8 = 1;
const NOWHERE: u8 = 0;
const EVERYWHERE: u8 = 1;
const ROWS: u8 = 2;

/// Past this a record is corrupt: a 16-bit palette of distinct Voxels and its words, and rows.
const MAX_RAW: usize = 1 + 4 + 1 + 4 * (1 << 16) + CHUNK_VOLUME * 2 + 1 + 4 * SeamOpenings::ROWS;

/// Little-endian throughout, so a cache reads alike on every platform.
pub fn encode(chunk: &Chunk, openings: &SeamOpenings, out: &mut Vec<u8>) {
    match chunk.packed() {
        Packed::Uniform(v) => {
            out.push(UNIFORM);
            out.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        Packed::Indexed {
            palette,
            bits,
            words,
        } => {
            out.push(INDEXED);
            out.extend_from_slice(&(palette.len() as u32).to_le_bytes());
            out.push(bits);
            for v in palette {
                out.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            for w in words {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
    }
    if *openings == SeamOpenings::nowhere() {
        out.push(NOWHERE);
    } else if *openings == SeamOpenings::everywhere() {
        out.push(EVERYWHERE);
    } else {
        out.push(ROWS);
        for r in openings.rows() {
            out.extend_from_slice(&r.to_le_bytes());
        }
    }
}

/// `None` for anything [`encode`] cannot have written.
pub fn decode(bytes: &[u8]) -> Option<(Chunk, SeamOpenings)> {
    let mut at = bytes;
    let chunk = match take::<1>(&mut at)?[0] {
        UNIFORM => Chunk::filled(Voxel::from_bits(u32::from_le_bytes(take(&mut at)?))),
        INDEXED => {
            let len = u32::from_le_bytes(take(&mut at)?) as usize;
            let bits = take::<1>(&mut at)?[0];
            if len > 1 << 16 || !matches!(bits, 1 | 2 | 4 | 8 | 16) {
                return None;
            }
            let palette = (0..len)
                .map(|_| Some(Voxel::from_bits(u32::from_le_bytes(take(&mut at)?))))
                .collect::<Option<Vec<_>>>()?;
            let words = (0..CHUNK_VOLUME * bits as usize / 64)
                .map(|_| Some(u64::from_le_bytes(take(&mut at)?)))
                .collect::<Option<Vec<_>>>()?;
            Chunk::from_packed(palette, bits, words)?
        }
        _ => return None,
    };
    let openings = match take::<1>(&mut at)?[0] {
        NOWHERE => SeamOpenings::nowhere(),
        EVERYWHERE => SeamOpenings::everywhere(),
        ROWS => {
            let mut rows = [0u32; SeamOpenings::ROWS];
            for r in &mut rows {
                *r = u32::from_le_bytes(take(&mut at)?);
            }
            SeamOpenings::from_rows(rows)
        }
        _ => return None,
    };
    at.is_empty().then_some((chunk, openings))
}

/// [`encode`], deflated in a zlib stream, whose checksum is what tells a torn write from a record.
pub fn encode_compressed(chunk: &Chunk, openings: &SeamOpenings, level: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    encode(chunk, openings, &mut raw);
    let mut z = ZlibEncoder::new(Vec::new(), Compression::new(level));
    z.write_all(&raw).expect("writing to a Vec cannot fail");
    z.finish().expect("writing to a Vec cannot fail")
}

pub fn decode_compressed(bytes: &[u8]) -> Option<(Chunk, SeamOpenings)> {
    let mut raw = Vec::new();
    // One byte past the largest record, so an overlong stream is refused without inflating it all.
    ZlibDecoder::new(bytes)
        .take(MAX_RAW as u64 + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() > MAX_RAW {
        return None;
    }
    decode(&raw)
}

fn take<const N: usize>(at: &mut &[u8]) -> Option<[u8; N]> {
    let (head, rest) = at.split_first_chunk::<N>()?;
    *at = rest;
    Some(*head)
}

const PACK_MAGIC: &[u8; 8] = b"TESCRS01";
const KEY_FILE: &str = "key";
/// A coordinate and a length.
const HEADER: usize = 16;
/// Level 1 needs the most speed on a miss; level 6 was a third smaller and three times slower.
const LEVEL: u32 = 1;

/// Opened by the first [`Store::get`] or [`Store::put`], on whichever thread asks, so the main
/// thread never reads the packs.
pub struct Store {
    dir: PathBuf,
    key: String,
    cap: u64,
    open: OnceLock<Option<Mutex<Packs>>>,
}

struct Packs {
    files: HashMap<u32, (Arc<File>, u64)>,
    index: HashMap<(u32, [i32; 3]), (u64, u32)>,
    bytes: u64,
}

impl Store {
    /// `key` names everything a cached Chunk depends on; a folder holding another is emptied.
    /// Past `cap` bytes nothing more is written, and a folder found past it is emptied.
    pub fn new(dir: PathBuf, key: String, cap: u64) -> Self {
        Store {
            dir,
            key,
            cap,
            open: OnceLock::new(),
        }
    }

    pub fn get(&self, level: u32, coord: [i32; 3]) -> Option<(Chunk, SeamOpenings)> {
        let packs = self.packs()?;
        let (file, at, len) = {
            let packs = packs.lock().ok()?;
            let &(at, len) = packs.index.get(&(level, coord))?;
            (Arc::clone(&packs.files.get(&level)?.0), at, len)
        };
        let mut bytes = vec![0; len as usize];
        read_at(&file, &mut bytes, at).ok()?;
        let read = decode_compressed(&bytes);
        if read.is_none()
            && let Ok(mut packs) = packs.lock()
        {
            // A put replaces it.
            packs.index.remove(&(level, coord));
        }
        read
    }

    pub fn put(&self, level: u32, coord: [i32; 3], chunk: &Chunk, openings: &SeamOpenings) {
        let Some(packs) = self.packs() else {
            return;
        };
        let body = encode_compressed(chunk, openings, LEVEL);
        let mut record = Vec::with_capacity(HEADER + body.len());
        for c in coord {
            record.extend_from_slice(&c.to_le_bytes());
        }
        record.extend_from_slice(&(body.len() as u32).to_le_bytes());
        record.extend_from_slice(&body);
        let Ok(mut packs) = packs.lock() else {
            return;
        };
        if packs.bytes + record.len() as u64 > self.cap {
            return;
        }
        let (file, end) = match packs.files.get(&level) {
            Some((file, end)) => (Arc::clone(file), *end),
            None => match self.create_pack(level) {
                Ok(file) => {
                    let file = Arc::new(file);
                    let end = PACK_MAGIC.len() as u64;
                    packs.files.insert(level, (Arc::clone(&file), end));
                    packs.bytes += end;
                    (file, end)
                }
                Err(_) => return,
            },
        };
        if write_at(&file, &record, end).is_err() {
            return;
        }
        let new_end = end + record.len() as u64;
        packs.files.insert(level, (file, new_end));
        packs.bytes += record.len() as u64;
        packs
            .index
            .insert((level, coord), (end + HEADER as u64, body.len() as u32));
    }

    fn packs(&self) -> Option<&Mutex<Packs>> {
        self.open
            .get_or_init(|| self.open().ok().map(Mutex::new))
            .as_ref()
    }

    fn open(&self) -> io::Result<Packs> {
        fs::create_dir_all(&self.dir)?;
        let key_path = self.dir.join(KEY_FILE);
        let same_key = fs::read_to_string(&key_path).is_ok_and(|k| k == self.key);
        let mut packs = Packs {
            files: HashMap::new(),
            index: HashMap::new(),
            bytes: 0,
        };
        if same_key {
            for entry in fs::read_dir(&self.dir)? {
                let path = entry?.path();
                let Some(level) = pack_level(&path) else {
                    continue;
                };
                let file = OpenOptions::new().read(true).write(true).open(&path)?;
                let end = scan(&file, level, &mut packs.index)?;
                packs.bytes += end;
                packs.files.insert(level, (Arc::new(file), end));
            }
            if packs.bytes <= self.cap {
                return Ok(packs);
            }
        }
        self.empty()?;
        let staged = self.dir.join("key.pending");
        fs::write(&staged, &self.key)?;
        fs::rename(&staged, &key_path)?;
        Ok(Packs {
            files: HashMap::new(),
            index: HashMap::new(),
            bytes: 0,
        })
    }

    /// Removes the key first, so a crash part way leaves a folder no key matches.
    fn empty(&self) -> io::Result<()> {
        match fs::remove_file(self.dir.join(KEY_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        for entry in fs::read_dir(&self.dir)? {
            let path = entry?.path();
            if pack_level(&path).is_some() {
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }

    fn create_pack(&self, level: u32) -> io::Result<File> {
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(self.dir.join(format!("L{level}.pack")))?;
        file.write_all(PACK_MAGIC)?;
        Ok(file)
    }
}

/// A key for [`Store::new`]: the SHA-256 of `parts`, each after its length, in hex.
pub fn key(parts: &[&[u8]]) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    for part in parts {
        digest.update((part.len() as u64).to_le_bytes());
        digest.update(part);
    }
    digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn pack_level(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    name.strip_prefix('L')?.strip_suffix(".pack")?.parse().ok()
}

/// Indexes every whole record and cuts off a torn last one; the last record of a coordinate wins.
/// Returns where the next record goes.
fn scan(
    file: &File,
    level: u32,
    index: &mut HashMap<(u32, [i32; 3]), (u64, u32)>,
) -> io::Result<u64> {
    let len = file.metadata()?.len();
    let mut reader = BufReader::new(file);
    let mut magic = [0u8; 8];
    if reader.read_exact(&mut magic).is_err() || &magic != PACK_MAGIC {
        file.set_len(0)?;
        let mut writer = file;
        writer.seek(SeekFrom::Start(0))?;
        writer.write_all(PACK_MAGIC)?;
        return Ok(PACK_MAGIC.len() as u64);
    }
    let mut at = PACK_MAGIC.len() as u64;
    loop {
        let mut header = [0u8; HEADER];
        if at + HEADER as u64 > len || reader.read_exact(&mut header).is_err() {
            break;
        }
        let word = |i: usize| <[u8; 4]>::try_from(&header[i * 4..i * 4 + 4]).expect("four bytes");
        let coord = [0, 1, 2].map(|i| i32::from_le_bytes(word(i)));
        let body = u32::from_le_bytes(word(3));
        let next = at + HEADER as u64 + u64::from(body);
        if next > len {
            break;
        }
        index.insert((level, coord), (at + HEADER as u64, body));
        reader.seek_relative(i64::from(body))?;
        at = next;
    }
    if at < len {
        file.set_len(at)?;
    }
    Ok(at)
}

#[cfg(unix)]
fn read_at(file: &File, buf: &mut [u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(file, buf, at)
}

#[cfg(unix)]
fn write_at(file: &File, buf: &[u8], at: u64) -> io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(file, buf, at)
}

#[cfg(windows)]
fn read_at(file: &File, mut buf: &mut [u8], mut at: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_read(buf, at)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => {
                buf = &mut buf[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(windows)]
fn write_at(file: &File, mut buf: &[u8], mut at: u64) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        match file.seek_write(buf, at)? {
            0 => return Err(io::ErrorKind::WriteZero.into()),
            n => {
                buf = &buf[n..];
                at += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CHUNK_SIZE;

    fn ground() -> Chunk {
        let mut c = Chunk::air();
        for x in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                for y in 0..(x + z) % 20 {
                    c.set(x, y, z, Voxel::cube(8 + ((x * z) % 40) as u16));
                }
            }
        }
        c
    }

    #[test]
    fn a_chunk_reads_back_with_its_packing() {
        let mut openings = SeamOpenings::nowhere();
        openings.set_open(0, [0, 5, 7]);
        for (chunk, openings) in [
            (Chunk::air(), SeamOpenings::everywhere()),
            (Chunk::filled(Voxel::cube(9)), SeamOpenings::nowhere()),
            (ground(), openings),
        ] {
            let bytes = encode_compressed(&chunk, &openings, 1);
            let (back, back_openings) = decode_compressed(&bytes).expect("a record reads back");
            assert!(back.same_packing(&chunk));
            assert_eq!(back_openings, openings);
        }
    }

    #[test]
    fn a_damaged_record_is_refused() {
        let bytes = encode_compressed(&ground(), &SeamOpenings::everywhere(), 1);
        for cut in [0, 1, bytes.len() / 2, bytes.len() - 1] {
            assert!(decode_compressed(&bytes[..cut]).is_none(), "cut at {cut}");
        }
        let mut flipped = bytes.clone();
        flipped[bytes.len() / 2] ^= 0x10;
        assert!(decode_compressed(&flipped).is_none());
        let mut raw = Vec::new();
        encode(&ground(), &SeamOpenings::everywhere(), &mut raw);
        raw.push(0);
        assert!(decode(&raw).is_none(), "trailing bytes");
    }

    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            Directory(
                std::env::temp_dir().join(format!("tesserae-coarse-{}", uuid::Uuid::new_v4())),
            )
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const CAP: u64 = 1 << 20;

    fn filled(dir: &Directory, key: &str) -> Store {
        let store = Store::new(dir.0.clone(), key.into(), CAP);
        store.put(1, [0, 1, 2], &ground(), &SeamOpenings::everywhere());
        store.put(
            2,
            [-3, 0, 5],
            &Chunk::filled(Voxel::cube(9)),
            &SeamOpenings::nowhere(),
        );
        store
    }

    #[test]
    fn a_reopened_store_hands_back_what_was_put() {
        let dir = Directory::new();
        drop(filled(&dir, "a"));
        let store = Store::new(dir.0.clone(), "a".into(), CAP);
        let (chunk, openings) = store.get(1, [0, 1, 2]).expect("kept");
        assert!(chunk.same_packing(&ground()));
        assert_eq!(openings, SeamOpenings::everywhere());
        assert!(store.get(2, [-3, 0, 5]).is_some());
        assert!(store.get(1, [-3, 0, 5]).is_none(), "levels are apart");
    }

    #[test]
    fn another_key_empties_the_store() {
        let dir = Directory::new();
        drop(filled(&dir, "a"));
        let store = Store::new(dir.0.clone(), "b".into(), CAP);
        assert!(store.get(1, [0, 1, 2]).is_none());
        drop(store);
        let again = Store::new(dir.0.clone(), "a".into(), CAP);
        assert!(
            again.get(1, [0, 1, 2]).is_none(),
            "nothing of the old key is left"
        );
    }

    #[test]
    fn a_torn_or_damaged_record_is_a_miss_and_is_written_again() {
        let dir = Directory::new();
        drop(filled(&dir, "a"));
        let pack = dir.0.join("L1.pack");
        let len = fs::metadata(&pack).unwrap().len();
        OpenOptions::new()
            .write(true)
            .open(&pack)
            .unwrap()
            .set_len(len - 3)
            .unwrap();
        let store = Store::new(dir.0.clone(), "a".into(), CAP);
        assert!(store.get(1, [0, 1, 2]).is_none(), "torn");
        store.put(1, [0, 1, 2], &ground(), &SeamOpenings::everywhere());
        drop(store);
        assert!(
            Store::new(dir.0.clone(), "a".into(), CAP)
                .get(1, [0, 1, 2])
                .is_some()
        );

        let mut bytes = fs::read(&pack).unwrap();
        let middle = bytes.len() - 40;
        bytes[middle] ^= 0x41;
        fs::write(&pack, bytes).unwrap();
        let store = Store::new(dir.0.clone(), "a".into(), CAP);
        assert!(store.get(1, [0, 1, 2]).is_none(), "damaged");
        assert!(
            store.get(2, [-3, 0, 5]).is_some(),
            "the other pack is whole"
        );
    }

    #[test]
    fn past_its_cap_a_store_writes_no_more_and_then_starts_again() {
        let dir = Directory::new();
        let record = encode_compressed(&ground(), &SeamOpenings::everywhere(), LEVEL).len() as u64;
        let cap = PACK_MAGIC.len() as u64 + HEADER as u64 + record;
        let store = Store::new(dir.0.clone(), "a".into(), cap);
        store.put(1, [0, 0, 0], &ground(), &SeamOpenings::everywhere());
        store.put(1, [1, 0, 0], &ground(), &SeamOpenings::everywhere());
        assert!(store.get(1, [0, 0, 0]).is_some());
        assert!(store.get(1, [1, 0, 0]).is_none(), "past the cap");
        drop(store);
        let smaller = Store::new(dir.0.clone(), "a".into(), cap - 1);
        assert!(
            smaller.get(1, [0, 0, 0]).is_none(),
            "a folder past the cap starts again"
        );
    }
}
