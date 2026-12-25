//! A C interface of nlprule, for WebAssembly and other languages.
//!
//! Bytes are passed as pointer and length. Functions which return bytes return a [Buffer], which has to be released with
//! [nlprule_buffer_free].

mod detect;
#[cfg(not(target_arch = "wasm32"))]
mod files;

use nlprule::{Rules, Tokenizer};
use serde_json::json;
use std::slice;

/// The tokenizer and rules of a language
pub struct Checker {
    tokenizer: Tokenizer,
    rules: Rules,
}

impl Checker {
    fn new(mut tokenizer: Tokenizer, mut rules: Rules, language: &[u8]) -> Option<Checker> {
        let language = std::str::from_utf8(language).ok()?;
        tokenizer.set_language(language);
        rules.set_language(language);
        Some(Checker { tokenizer, rules })
    }

    /// The JSON of [nlprule_check]
    fn check(&self, text: &str) -> Vec<u8> {
        // the indices of matches mostly increase, so counting starts at the last one
        let mut last = (0, 0);
        let mut index = |byte: usize| {
            if byte < last.0 {
                last = (0, 0);
            }
            last = (byte, last.1 + text[last.0..byte].encode_utf16().count());
            last.1
        };
        let found = self.rules.suggest(text, &self.tokenizer);
        let found = found.iter().map(|suggestion| {
            let span = suggestion.span().byte();
            json!({
                "rule": suggestion.source(),
                "start": index(span.start),
                "end": index(span.end),
                "message": suggestion.message(),
                "replacements": suggestion.replacements(),
            })
        });
        serde_json::Value::Array(found.collect()).to_string().into_bytes()
    }
}

/// Bytes which are passed to a function. Other languages may pass null for an empty text, which a slice must not have.
unsafe fn bytes<'a>(data: *const u8, length: usize) -> &'a [u8] {
    if length == 0 {
        &[]
    } else {
        slice::from_raw_parts(data, length)
    }
}

/// A bug in a rule must not end the app. Only works if the library is built with `panic = "unwind"`.
fn guarded<T>(function: impl FnOnce() -> Option<T>) -> Option<T> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(function)).ok().flatten()
}

#[repr(C)]
pub struct Buffer {
    data: *mut u8,
    length: usize,
}

impl Buffer {
    fn new(bytes: Vec<u8>) -> *mut Buffer {
        let mut bytes = bytes.into_boxed_slice();
        let buffer = Buffer { data: bytes.as_mut_ptr(), length: bytes.len() };
        std::mem::forget(bytes);
        Box::into_raw(Box::new(buffer))
    }
}

/// Memory for bytes which are passed to the other functions. Only needed for WebAssembly.
#[no_mangle]
pub extern "C" fn nlprule_allocate(length: usize) -> *mut u8 {
    let mut bytes = vec![0; length].into_boxed_slice();
    let data = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    data
}

/// # Safety
/// The memory must be from [nlprule_allocate], with the same length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_free(data: *mut u8, length: usize) {
    drop(Box::from_raw(slice::from_raw_parts_mut(data, length)));
}

/// # Safety
/// The buffer must be from a function of this crate, and not be released yet.
#[no_mangle]
pub unsafe extern "C" fn nlprule_buffer_free(buffer: *mut Buffer) {
    let buffer = Box::from_raw(buffer);
    nlprule_free(buffer.data, buffer.length);
}

/// Sets the current date, which some rules need. WebAssembly has no clock, so it has to be called there.
#[no_mangle]
pub extern "C" fn nlprule_set_today(year: i32, month: u32, day: u32) {
    nlprule::set_today(year, month, day);
}

/// Loads a language from the content of its files, with a code like "de" or "pt-BR". Returns null if they are not valid.
///
/// # Safety
/// The pointers must be valid for their lengths.
#[no_mangle]
pub unsafe extern "C" fn nlprule_load(
    tokenizer: *const u8,
    tokenizer_length: usize,
    rules: *const u8,
    rules_length: usize,
    language: *const u8,
    language_length: usize,
) -> *mut Checker {
    let load = || {
        let tokenizer = Tokenizer::from_reader(bytes(tokenizer, tokenizer_length)).ok()?;
        let rules = Rules::from_reader(bytes(rules, rules_length)).ok()?;
        Checker::new(tokenizer, rules, bytes(language, language_length))
    };
    guarded(load).map_or(std::ptr::null_mut(), |checker| Box::into_raw(Box::new(checker)))
}

/// # Safety
/// The checker must be from [nlprule_load], and not be released yet.
#[no_mangle]
pub unsafe extern "C" fn nlprule_unload(checker: *mut Checker) {
    drop(Box::from_raw(checker));
}

/// Checks a text. Returns a JSON array of objects with `rule`, `start` and `end` (UTF-16 indices, as in JavaScript and
/// Kotlin), `message` and `replacements`. Null if the text is not valid UTF-8. Several threads can use a checker at once.
///
/// # Safety
/// The checker must be from [nlprule_load], and the pointer be valid for the length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_check(checker: *const Checker, text: *const u8, length: usize) -> *mut Buffer {
    let checker = &*checker;
    let check = || Some(checker.check(std::str::from_utf8(bytes(text, length)).ok()?));
    guarded(check).map_or(std::ptr::null_mut(), Buffer::new)
}

/// The content of the file of a tokenizer (part 0) or of rules (1) in the form of [nlprule_unpacked], with all variants
/// of the language. [nlprule_load] can load any of them from it, so one stored copy is enough. Null if it is not valid.
///
/// # Safety
/// The pointer must be valid for the length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_unpack(file: *const u8, length: usize, part: u32) -> *mut Buffer {
    let file = bytes(file, length);
    let unpack = || {
        let mut bytes = Vec::new();
        match part {
            0 => Tokenizer::from_reader(file).ok()?.to_writer_unpacked(&mut bytes).ok()?,
            _ => Rules::from_reader(file).ok()?.to_writer_unpacked(&mut bytes).ok()?,
        };
        Some(bytes)
    };
    guarded(unpack).map_or(std::ptr::null_mut(), Buffer::new)
}

/// The codes of the variants in a file of rules as a JSON array, the default one first. Null if it is not valid.
///
/// # Safety
/// The pointer must be valid for the length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_variants(rules: *const u8, length: usize) -> *mut Buffer {
    match Rules::from_reader(bytes(rules, length)) {
        Ok(rules) => Buffer::new(json!(rules.variants()).to_string().into_bytes()),
        Err(_) => std::ptr::null_mut(),
    }
}

/// The language a text is written in, out of `candidates`: our codes separated by commas, like "de,en". Returns its code,
/// or null if the text is too short or unclear, or not valid UTF-8. Needs no loaded language.
///
/// # Safety
/// The pointers must be valid for their lengths.
#[no_mangle]
pub unsafe extern "C" fn nlprule_detect(
    text: *const u8,
    length: usize,
    candidates: *const u8,
    candidates_length: usize,
) -> *mut Buffer {
    let detect = || {
        let text = std::str::from_utf8(bytes(text, length)).ok()?;
        let candidates = std::str::from_utf8(bytes(candidates, candidates_length)).ok()?;
        detect::detect(text, candidates)
    };
    guarded(detect).map_or(std::ptr::null_mut(), |code| Buffer::new(code.as_bytes().to_vec()))
}

/// The content of the file of the tokenizer (0) or the rules (1) in a form which loads many times faster, but is larger.
/// It is meant to be stored on the device after the first start. Null if it can not be created. Only for
/// languages without variants, or their default one: the others can not be loaded from it, see [nlprule_unpack].
///
/// # Safety
/// The checker must be from [nlprule_load].
#[no_mangle]
pub unsafe extern "C" fn nlprule_unpacked(checker: *const Checker, part: u32) -> *mut Buffer {
    let mut bytes = Vec::new();
    let result = match part {
        0 => (*checker).tokenizer.to_writer_unpacked(&mut bytes),
        _ => (*checker).rules.to_writer_unpacked(&mut bytes),
    };
    result.map_or(std::ptr::null_mut(), |_| Buffer::new(bytes))
}

#[cfg(test)]
mod tests {
    fn is_shareable<T: Send + Sync>() {}

    /// The documentation of [nlprule_check](crate::nlprule_check) promises it.
    #[test]
    fn checkers_can_be_shared_by_threads() {
        is_shareable::<crate::Checker>();
    }
}
