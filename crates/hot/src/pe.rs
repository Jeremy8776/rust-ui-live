//! Finds the PDB that belongs to a Windows executable.
//!
//! The linker records the PDB's identifier and path in the executable's debug directory (a
//! CodeView `RSDS` record). Under dx the recorded path is only a file name, and dx copies the
//! executable away from its PDB, so [`candidates`] also looks through the Cargo target
//! directory. The identifier then tells the right PDB from a stale one.
use crate::pdb::{u16_at, u32_at};
use std::{
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// The PDB an executable was linked with: its identifier and the path the linker recorded.
#[derive(Debug, PartialEq)]
pub struct PdbRef {
    pub identity: [u8; 16],
    pub path: PathBuf,
}

/// Where the PDB may be, most likely first: the recorded path, beside the executable, then
/// (for `TARGET/dx/APP/PROFILE/PLATFORM/app/APP.exe`) Cargo's output directories in `TARGET`.
pub fn candidates(exe: &Path, recorded: &Path) -> Vec<PathBuf> {
    let Some(name) = recorded.file_name() else {
        return vec![];
    };
    let mut found = vec![recorded.to_path_buf()];
    found.extend(exe.parent().map(|directory| directory.join(name)));
    let target = exe
        .ancestors()
        .find(|path| path.file_name().is_some_and(|name| name == "dx"))
        .and_then(Path::parent);
    for first in target.into_iter().flat_map(directories) {
        found.push(first.join(name));
        found.extend(directories(&first).map(|second| second.join(name)));
    }
    found.retain(|path| path.is_file());
    found
}

fn directories(parent: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
}

const DEBUG_DIRECTORY: usize = 6;
const CODEVIEW: u32 = 2;

pub fn pdb_ref(file: &mut (impl Read + Seek)) -> Result<PdbRef, String> {
    let start = read_at(file, 0, 0x40)?;
    if start.get(..2) != Some(b"MZ") {
        return Err("Not a Windows executable".into());
    }
    let pe = u64::from(u32_at(&start, 0x3c)?);
    let coff = read_at(file, pe, 24)?;
    if coff.get(..4) != Some(b"PE\0\0") {
        return Err("Not a Windows executable".into());
    }
    let section_count = usize::from(u16_at(&coff, 6)?);
    let optional_size = usize::from(u16_at(&coff, 20)?);
    let optional = read_at(file, pe + 24, optional_size)?;
    // Data directories start after the fixed fields: 96 bytes for PE32, 112 for PE32+.
    let directories = match u16_at(&optional, 0)? {
        0x10b => 96,
        0x20b => 112,
        _ => return Err("Unknown executable format".into()),
    };
    let entry = directories + DEBUG_DIRECTORY * 8;
    let (debug_rva, debug_size) = (u32_at(&optional, entry)?, u32_at(&optional, entry + 4)?);
    let sections = read_at(file, pe + 24 + optional_size as u64, section_count * 40)?;
    let offset = sections
        .as_chunks::<40>()
        .0
        .iter()
        .find_map(|section| {
            let size = u32_at(section, 8).ok()?.max(u32_at(section, 16).ok()?);
            let base = u32_at(section, 12).ok()?;
            (base..base.saturating_add(size))
                .contains(&debug_rva)
                .then(|| u32_at(section, 20).ok().map(|raw| raw + (debug_rva - base)))?
        })
        .ok_or("The executable has no debug directory, so its PDB is unknown")?;
    let debug = read_at(file, u64::from(offset), debug_size.min(28 * 64) as usize)?;
    for entry in debug.as_chunks::<28>().0 {
        if u32_at(entry, 12)? != CODEVIEW {
            continue;
        }
        let size = u32_at(entry, 16)?.min(4096) as usize;
        let record = read_at(file, u64::from(u32_at(entry, 24)?), size)?;
        // "RSDS", a 16-byte identifier, a 4-byte age, then the path, NUL-terminated.
        if record.get(..4) == Some(b"RSDS")
            && let Some(identity) = record.get(4..20)
            && let Some(path) = record.get(24..)
        {
            let path = path.split(|byte| *byte == 0).next().unwrap_or_default();
            return Ok(PdbRef {
                identity: identity.try_into().map_err(|_| "Damaged CodeView record")?,
                path: PathBuf::from(String::from_utf8_lossy(path).into_owned()),
            });
        }
    }
    Err("The executable does not name a PDB".into())
}

fn read_at(file: &mut (impl Read + Seek), offset: u64, length: usize) -> Result<Vec<u8>, String> {
    let mut bytes = vec![0u8; length];
    file.seek(SeekFrom::Start(offset))
        .and_then(|_| file.read_exact(&mut bytes))
        .map_err(|error| format!("Cannot read the executable: {error}"))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// A PE32+ file with one section that holds a debug directory and its CodeView record.
    fn executable(pdb: &str) -> Vec<u8> {
        let mut file = vec![0u8; 0x400];
        file[..2].copy_from_slice(b"MZ");
        file[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        file[0x80..0x84].copy_from_slice(b"PE\0\0");
        file[0x86..0x88].copy_from_slice(&1u16.to_le_bytes());
        file[0x94..0x96].copy_from_slice(&240u16.to_le_bytes());
        let optional = 0x98;
        file[optional..optional + 2].copy_from_slice(&0x20bu16.to_le_bytes());
        let entry = optional + 112 + DEBUG_DIRECTORY * 8;
        file[entry..entry + 4].copy_from_slice(&0x2010u32.to_le_bytes());
        // Two entries: one of another type first, which must be skipped.
        file[entry + 4..entry + 8].copy_from_slice(&56u32.to_le_bytes());
        let section = optional + 240;
        file[section + 8..section + 12].copy_from_slice(&0x200u32.to_le_bytes());
        file[section + 12..section + 16].copy_from_slice(&0x2000u32.to_le_bytes());
        file[section + 16..section + 20].copy_from_slice(&0x200u32.to_le_bytes());
        file[section + 20..section + 24].copy_from_slice(&0x200u32.to_le_bytes());
        let debug = 0x210;
        file[debug + 12..debug + 16].copy_from_slice(&13u32.to_le_bytes());
        let second = debug + 28;
        file[second + 12..second + 16].copy_from_slice(&CODEVIEW.to_le_bytes());
        file[second + 16..second + 20].copy_from_slice(&(25 + pdb.len() as u32).to_le_bytes());
        file[second + 24..second + 28].copy_from_slice(&0x300u32.to_le_bytes());
        file[0x300..0x304].copy_from_slice(b"RSDS");
        file[0x304..0x314].fill(7);
        file[0x318..0x318 + pdb.len()].copy_from_slice(pdb.as_bytes());
        file
    }

    #[test]
    fn the_codeview_record_names_the_pdb() {
        let path = "C:\\build\\target\\desktop-dev\\demo_app.pdb";
        assert_eq!(
            pdb_ref(&mut Cursor::new(executable(path))).unwrap(),
            PdbRef {
                identity: [7; 16],
                path: PathBuf::from(path)
            }
        );
    }

    #[test]
    fn a_bare_pdb_name_is_found_in_the_cargo_target_directory_of_a_dx_build() {
        let target = std::env::temp_dir().join(format!("rust-ui-live-pe-{}", std::process::id()));
        let app = target.join("dx/demo/debug/windows/app");
        let output = target.join("x86_64-pc-windows-msvc/desktop-dev");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::create_dir_all(&output).unwrap();
        std::fs::write(output.join("demo.pdb"), b"").unwrap();
        let found = candidates(&app.join("demo-1234.exe"), Path::new("demo.pdb"));
        let beside = candidates(Path::new("nowhere/demo.exe"), Path::new("demo.pdb"));
        std::fs::remove_dir_all(&target).unwrap();
        assert_eq!(found, [output.join("demo.pdb")]);
        assert!(beside.is_empty());
    }

    #[test]
    fn other_files_are_errors_not_panics() {
        assert!(pdb_ref(&mut Cursor::new(b"plain text".to_vec())).is_err());
        let mut truncated = executable("demo.pdb");
        truncated.truncate(0x250);
        assert!(pdb_ref(&mut Cursor::new(truncated)).is_err());
        let mut no_debug = executable("demo.pdb");
        let entry = 0x98 + 112 + DEBUG_DIRECTORY * 8;
        no_debug[entry..entry + 8].fill(0);
        assert!(pdb_ref(&mut Cursor::new(no_debug)).is_err());
    }
}
