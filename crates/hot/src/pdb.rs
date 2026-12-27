//! A minimal PDB reader: the public symbols of a Windows executable, by address.
//!
//! dx finds the functions it can patch in this same table, so a boundary that is missing
//! here is one dx cannot remap. Only what that check needs is read: the MSF container, the
//! DBI header, the section headers and the `S_PUB32` records. Safe Rust and `std` only.
//!
//! Layout reference: LLVM's "The PDB File Format" (MSF, DBI stream, public symbols).
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::PathBuf,
};

const MAGIC: &[u8; 32] = b"Microsoft C/C++ MSF 7.00\r\n\x1aDS\0\0\0";
const INFO_STREAM: usize = 1;
const DBI_STREAM: usize = 3;
const S_PUB32: u16 = 0x110e;
/// Refuse absurd sizes from a damaged file instead of allocating them.
const MAX_STREAM: u32 = 1 << 30;

/// Public symbol names by relative virtual address (RVA).
#[derive(Debug, Default)]
pub struct Publics {
    by_rva: HashMap<u32, Vec<String>>,
    main: Option<u32>,
}

impl Publics {
    pub fn insert(&mut self, rva: u32, name: String) {
        if name == "main" {
            self.main = Some(rva);
        }
        self.by_rva.entry(rva).or_default().push(name);
    }

    pub fn at(&self, rva: u32) -> &[String] {
        self.by_rva.get(&rva).map_or(&[], Vec::as_slice)
    }

    /// The RVA of `main`, the anchor dx and subsecond share to undo address randomisation.
    pub fn main(&self) -> Option<u32> {
        self.main
    }
}

/// Reads the first of `paths` that opens and belongs to the executable. A file that is locked,
/// damaged or stale must not hide a good one after it. The error is that of the last path
/// tried; `None` means there was no path to try.
pub fn read_first(paths: &[PathBuf], identity: &[u8; 16]) -> Option<Result<Publics, String>> {
    let mut last = None;
    for path in paths {
        let result = File::open(path)
            .map_err(io)
            .and_then(|file| read(&mut BufReader::new(file), identity));
        match result {
            Ok(publics) => return Some(Ok(publics)),
            Err(error) => last = Some(Err(format!("{}: {error}", path.display()))),
        }
    }
    last
}

/// Reads the public symbols. `identity` is the identifier the executable records for its
/// PDB; a file with another one belongs to a different build and is refused.
pub fn read(file: &mut (impl Read + Seek), identity: &[u8; 16]) -> Result<Publics, String> {
    let mut msf = Msf::open(file)?;
    // The PDB information stream: version, timestamp, age, then the 16-byte identifier.
    if msf.stream(INFO_STREAM)?.get(12..28) != Some(identity) {
        return Err("PDB is from a different build of the executable".into());
    }
    let dbi = msf.stream(DBI_STREAM)?;
    let symbols = msf.stream(usize::from(u16_at(&dbi, 20)?))?;
    // Substreams follow the 64-byte header in a fixed order; the optional debug header is last.
    let mut optional = 64usize;
    for offset in [24, 28, 32, 36, 40, 52] {
        optional += u32_at(&dbi, offset)? as usize;
    }
    // Entry 5 of the optional debug header names the stream of section headers.
    let sections = msf.stream(usize::from(u16_at(&dbi, optional + 10)?))?;
    let bases = sections
        .as_chunks::<40>()
        .0
        .iter()
        .map(|header| u32_at(header, 12))
        .collect::<Result<Vec<_>, _>>()?;

    let mut publics = Publics::default();
    let mut position = 0;
    while position + 4 <= symbols.len() {
        let length = usize::from(u16_at(&symbols, position)?);
        let end = position + 2 + length;
        if length < 2 || end > symbols.len() {
            return Err("PDB symbol records are damaged".into());
        }
        let data = &symbols[position + 4..end];
        if u16_at(&symbols, position + 2)? == S_PUB32 && data.len() > 10 {
            let segment = usize::from(u16_at(data, 8)?);
            let name = data[10..]
                .split(|byte| *byte == 0)
                .next()
                .unwrap_or_default();
            if let Some(base) = segment.checked_sub(1).and_then(|index| bases.get(index)) {
                publics.insert(
                    base.wrapping_add(u32_at(data, 4)?),
                    String::from_utf8_lossy(name).into_owned(),
                );
            }
        }
        position = end;
    }
    Ok(publics)
}

/// The multi-stream container: fixed-size blocks, and a directory that lists each stream's.
struct Msf<'a, F> {
    file: &'a mut F,
    block_size: u32,
    streams: Vec<(u32, Vec<u32>)>,
}

impl<'a, F: Read + Seek> Msf<'a, F> {
    fn open(file: &'a mut F) -> Result<Self, String> {
        let mut header = [0u8; 56];
        file.seek(SeekFrom::Start(0)).map_err(io)?;
        file.read_exact(&mut header).map_err(io)?;
        if &header[..32] != MAGIC {
            return Err("Not a PDB file (MSF 7.00)".into());
        }
        let block_size = u32_at(&header, 32)?;
        let directory_size = u32_at(&header, 44)?;
        if !block_size.is_power_of_two()
            || !(512..=65536).contains(&block_size)
            || directory_size > MAX_STREAM
        {
            return Err("PDB header is damaged".into());
        }
        let mut msf = Self {
            file,
            block_size,
            streams: vec![],
        };
        let directory_blocks = directory_size.div_ceil(block_size);
        if directory_blocks * 4 > block_size {
            return Err("PDB is too large for this reader".into());
        }
        let map = msf.blocks(&[u32_at(&header, 52)?], directory_blocks * 4)?;
        let map = words(&map)?;
        let directory = words(&msf.blocks(&map, directory_size)?)?;
        let count = *directory.first().ok_or("PDB directory is empty")? as usize;
        let sizes = directory
            .get(1..1 + count)
            .ok_or("PDB directory is short")?;
        let mut next = 1 + count;
        for size in sizes {
            // 0xFFFFFFFF marks a stream that does not exist.
            let size = if *size == u32::MAX { 0 } else { *size };
            let blocks = size.div_ceil(block_size) as usize;
            let list = directory
                .get(next..next + blocks)
                .ok_or("PDB directory is short")?;
            msf.streams.push((size, list.to_vec()));
            next += blocks;
        }
        Ok(msf)
    }

    fn stream(&mut self, index: usize) -> Result<Vec<u8>, String> {
        let (size, blocks) = self
            .streams
            .get(index)
            .cloned()
            .ok_or_else(|| format!("PDB has no stream {index}"))?;
        if size > MAX_STREAM {
            return Err("PDB stream is too large for this reader".into());
        }
        self.blocks(&blocks, size)
    }

    fn blocks(&mut self, blocks: &[u32], size: u32) -> Result<Vec<u8>, String> {
        let mut bytes = vec![0u8; blocks.len() * self.block_size as usize];
        for (chunk, block) in bytes.chunks_exact_mut(self.block_size as usize).zip(blocks) {
            let offset = u64::from(*block) * u64::from(self.block_size);
            self.file.seek(SeekFrom::Start(offset)).map_err(io)?;
            self.file.read_exact(chunk).map_err(io)?;
        }
        if bytes.len() < size as usize {
            return Err("PDB stream is shorter than its directory entry".into());
        }
        bytes.truncate(size as usize);
        Ok(bytes)
    }
}

fn io(error: std::io::Error) -> String {
    format!("Cannot read the PDB: {error}")
}

fn words(bytes: &[u8]) -> Result<Vec<u32>, String> {
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|word| u32::from_le_bytes(*word))
        .collect())
}

pub fn u16_at(bytes: &[u8], offset: usize) -> Result<u16, String> {
    bytes
        .get(offset..offset + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| "File is shorter than its headers say".into())
}

pub fn u32_at(bytes: &[u8], offset: usize) -> Result<u32, String> {
    bytes
        .get(offset..offset + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| "File is shorter than its headers say".into())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Cursor;

    const BLOCK: usize = 512;
    pub const IDENTITY: [u8; 16] = [7; 16];

    /// Builds a PDB that holds only what `read` uses: public symbols `(segment, offset, name)`
    /// and one section base per segment.
    pub fn build(sections: &[u32], publics: &[(u16, u32, &str)]) -> Vec<u8> {
        let mut records = vec![];
        // A record of another kind first: the reader must step over it.
        records.extend([6u8, 0, 0x0c, 0x11, 1, 2, 3, 4]);
        for (segment, offset, name) in publics {
            let mut data = 2u32.to_le_bytes().to_vec();
            data.extend(offset.to_le_bytes());
            data.extend(segment.to_le_bytes());
            data.extend(name.bytes());
            data.push(0);
            records.extend((data.len() as u16 + 2).to_le_bytes());
            records.extend(S_PUB32.to_le_bytes());
            records.extend(data);
        }
        let mut headers = vec![];
        for base in sections {
            let mut header = [0u8; 40];
            header[12..16].copy_from_slice(&base.to_le_bytes());
            headers.extend(header);
        }
        // DBI: symbol records in stream 4, a 3-byte module substream to offset the optional
        // debug header, then that header with the section stream (5) in entry 5.
        let mut dbi = vec![0u8; 64];
        dbi[20..22].copy_from_slice(&4u16.to_le_bytes());
        dbi[24..28].copy_from_slice(&3u32.to_le_bytes());
        dbi[48..52].copy_from_slice(&12u32.to_le_bytes());
        dbi.extend([0xaa; 3]);
        dbi.extend([0xff; 10]);
        dbi.extend(5u16.to_le_bytes());

        let info = [&[0u8; 12][..], &IDENTITY].concat();
        let streams = [vec![], info, vec![], dbi, records, headers];
        let mut file = vec![0u8; BLOCK * 3];
        let mut directory = (streams.len() as u32).to_le_bytes().to_vec();
        for stream in &streams {
            directory.extend((stream.len() as u32).to_le_bytes());
        }
        for stream in &streams {
            for chunk in stream.chunks(BLOCK) {
                directory.extend(((file.len() / BLOCK) as u32).to_le_bytes());
                file.extend(chunk);
                file.resize(file.len().next_multiple_of(BLOCK), 0);
            }
        }
        let mut map = vec![];
        for chunk in directory.chunks(BLOCK) {
            map.extend(((file.len() / BLOCK) as u32).to_le_bytes());
            file.extend(chunk);
            file.resize(file.len().next_multiple_of(BLOCK), 0);
        }
        let map_block = (file.len() / BLOCK) as u32;
        file.extend(map);
        file.resize(file.len().next_multiple_of(BLOCK), 0);
        file[..32].copy_from_slice(MAGIC);
        file[32..36].copy_from_slice(&(BLOCK as u32).to_le_bytes());
        let blocks = (file.len() / BLOCK) as u32;
        file[40..44].copy_from_slice(&blocks.to_le_bytes());
        file[44..48].copy_from_slice(&(directory.len() as u32).to_le_bytes());
        file[52..56].copy_from_slice(&map_block.to_le_bytes());
        file
    }

    #[test]
    fn public_symbols_resolve_to_section_base_plus_offset() {
        let long_name = "x".repeat(700);
        let file = build(
            &[0x1000, 0x9000],
            &[
                (1, 0x40, "main"),
                (2, 0x10, "_ZN2ui4live8exported4page17h0123456789abcdefE"),
                (2, 0x10, "folded_alias"),
                (1, 0x80, &long_name),
                (7, 0x00, "segment_out_of_range"),
            ],
        );
        let publics = read(&mut Cursor::new(file), &IDENTITY).unwrap();
        assert_eq!(publics.main(), Some(0x1040));
        assert_eq!(publics.at(0x9010).len(), 2);
        // The long name pushes the record stream across a block boundary.
        assert_eq!(publics.at(0x1080), [long_name]);
        assert!(publics.at(0x1041).is_empty());
        assert_eq!(publics.by_rva.len(), 3);
    }

    #[test]
    fn damaged_files_are_errors_not_panics() {
        let file = build(&[0x1000], &[(1, 0, "main")]);
        let read = |bytes: Vec<u8>| read(&mut Cursor::new(bytes), &IDENTITY);
        assert!(read(file.clone()).is_ok());
        assert!(read(b"MZ not a pdb".to_vec()).is_err());
        assert!(read(file[..file.len() - BLOCK].to_vec()).is_err());
        let mut wrong_size = file.clone();
        wrong_size[32..36].copy_from_slice(&3u32.to_le_bytes());
        assert!(read(wrong_size).is_err());
        let mut huge_directory = file.clone();
        huge_directory[44..48].copy_from_slice(&0x3000_0000u32.to_le_bytes());
        assert!(read(huge_directory).is_err());
    }

    #[test]
    fn a_pdb_from_another_build_is_refused() {
        let file = build(&[0x1000], &[(1, 0, "main")]);
        let error = super::read(&mut Cursor::new(file), &[8; 16]).unwrap_err();
        assert!(error.contains("different build"));
    }

    #[test]
    fn a_candidate_that_cannot_be_opened_does_not_hide_a_good_one() {
        let dir = std::env::temp_dir().join(format!("rust-ui-live-pdb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let [gone, damaged, good] = ["gone", "damaged", "good"].map(|name| dir.join(name));
        std::fs::write(&damaged, b"MZ not a pdb").unwrap();
        std::fs::write(&good, build(&[0x1000], &[(1, 0x40, "main")])).unwrap();
        let found = read_first(&[gone.clone(), damaged.clone(), good], &IDENTITY);
        let none_good = read_first(&[damaged, gone.clone()], &IDENTITY);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.unwrap().unwrap().main(), Some(0x1040));
        let error = none_good.unwrap().unwrap_err();
        assert!(error.starts_with(&gone.display().to_string()), "{error}");
        assert!(read_first(&[], &IDENTITY).is_none());
    }
}
