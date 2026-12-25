//! Loading from files, for apps. The bytes never pass through the memory of the app's own language, which is limited on
//! Android. WebAssembly has no files.

use crate::{bytes, guarded, Checker};
use nlprule::{Rules, Tokenizer};
use std::{
    convert::TryInto,
    ffi::OsString,
    fs::File,
    io::{BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

/// At the end of a stored file: the length and the checksum of the rest.
const FOOTER_LENGTH: usize = 16;

/// Finds accidental damage, at several GB per second. Every step is reversible, so a change of one word always changes it.
fn checksum(content: &[u8]) -> u64 {
    const FACTOR: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut sum = content.len() as u64;
    let mut words = content.chunks_exact(8);
    for word in &mut words {
        sum = (sum ^ u64::from_le_bytes(word.try_into().expect("a word has 8 bytes"))).wrapping_mul(FACTOR).rotate_left(29);
    }
    for byte in words.remainder() {
        sum = (sum ^ u64::from(*byte)).wrapping_mul(FACTOR).rotate_left(29);
    }
    sum
}

/// A file (`.bin`, or `.br` if it is compressed with Brotli) in the unpacked form.
fn unpack(source: &Path, part: u32) -> Option<Vec<u8>> {
    let file = BufReader::new(File::open(source).ok()?);
    let reader: Box<dyn Read> = if source.extension().map_or(false, |extension| extension == "br") {
        Box::new(BufReader::new(brotli_decompressor::Decompressor::new(file, 1 << 16)))
    } else {
        Box::new(file)
    };
    let mut content = Vec::new();
    match part {
        0 => Tokenizer::from_reader(reader).ok()?.to_writer_unpacked(&mut content).ok()?,
        _ => Rules::from_reader(reader).ok()?.to_writer_unpacked(&mut content).ok()?,
    };
    Some(content)
}

/// Writes to a new file next to `destination` first, so there is never a half of a file, also with several processes.
fn store(content: &[u8], destination: &Path) -> std::io::Result<()> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let mut name: OsString = destination.as_os_str().to_owned();
    name.push(format!(".{}-{}.tmp", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
    let temporary = PathBuf::from(name);
    let result = File::create(&temporary).and_then(|mut file| {
        file.write_all(content)?;
        file.write_all(&(content.len() as u64).to_le_bytes())?;
        file.write_all(&checksum(content).to_le_bytes())?;
        drop(file);
        std::fs::rename(&temporary, destination)
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// The content of a file written by [store], or `None` if it is missing or damaged.
fn read_stored(path: &Path) -> Option<Vec<u8>> {
    let mut content = std::fs::read(path).ok()?;
    let length = content.len().checked_sub(FOOTER_LENGTH)?;
    let number = |start: usize| content[start..start + 8].try_into().map(u64::from_le_bytes).ok();
    if number(length)? != length as u64 || number(length + 8)? != checksum(&content[..length]) {
        return None;
    }
    content.truncate(length);
    Some(content)
}

unsafe fn path<'a>(data: *const u8, length: usize) -> Option<&'a Path> {
    std::str::from_utf8(bytes(data, length)).ok().map(Path::new)
}

/// Unpacks a file of a language, a tokenizer (part 0) or rules (1), and stores it for [nlprule_load_stored]. The source
/// can be compressed with Brotli, then its name has to end with `.br`. The destination is replaced in one step, and its
/// directory has to exist. The stored file has all variants of the language. Returns whether it worked.
///
/// # Safety
/// The pointers must be valid for their lengths. They are paths in UTF-8.
#[no_mangle]
pub unsafe extern "C" fn nlprule_store(
    source: *const u8,
    source_length: usize,
    part: u32,
    destination: *const u8,
    destination_length: usize,
) -> bool {
    guarded(|| store(&unpack(path(source, source_length)?, part)?, path(destination, destination_length)?).ok()).is_some()
}

/// Loads a language from files written by [nlprule_store], otherwise like [nlprule_load](crate::nlprule_load). Null if
/// one of them is missing or damaged, then they have to be stored again.
///
/// # Safety
/// The pointers must be valid for their lengths. The paths are in UTF-8.
#[no_mangle]
pub unsafe extern "C" fn nlprule_load_stored(
    tokenizer: *const u8,
    tokenizer_length: usize,
    rules: *const u8,
    rules_length: usize,
    language: *const u8,
    language_length: usize,
) -> *mut Checker {
    let load = || {
        let tokenizer = Tokenizer::from_reader(&*read_stored(path(tokenizer, tokenizer_length)?)?).ok()?;
        let rules = Rules::from_reader(&*read_stored(path(rules, rules_length)?)?).ok()?;
        Checker::new(tokenizer, rules, bytes(language, language_length))
    };
    guarded(load).map_or(std::ptr::null_mut(), |checker| Box::into_raw(Box::new(checker)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damaged_files_are_not_read() {
        let directory = std::env::temp_dir().join(format!("nlprule-ffi-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let file = directory.join("stored");
        let content: Vec<u8> = (0..1003u32).map(|number| (number * 7) as u8).collect();
        store(&content, &file).unwrap();
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        assert_eq!(read_stored(&file).as_ref(), Some(&content));

        let stored = std::fs::read(&file).unwrap();
        for position in [0, 500, 1002, 1003, 1018] {
            let mut damaged = stored.clone();
            damaged[position] ^= 1;
            std::fs::write(&file, &damaged).unwrap();
            assert_eq!(read_stored(&file), None, "{}", position);
        }
        for length in [0, 10, 16, 1000, 1018] {
            std::fs::write(&file, &stored[..length]).unwrap();
            assert_eq!(read_stored(&file), None, "{}", length);
        }
        std::fs::remove_dir_all(&directory).unwrap();
        assert_eq!(read_stored(&file), None);
    }
}
