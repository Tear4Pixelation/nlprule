//! A C interface of nlprule, for WebAssembly and other languages.
//!
//! Bytes are passed as pointer and length. Functions which return bytes return a [Buffer], which has to be released with
//! [nlprule_buffer_free].

mod detect;

use nlprule::{Rules, Tokenizer};
use serde_json::json;
use std::slice;

/// The tokenizer and rules of a language
pub struct Checker {
    tokenizer: Tokenizer,
    rules: Rules,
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
        let tokenizer = Tokenizer::from_reader(slice::from_raw_parts(tokenizer, tokenizer_length)).ok()?;
        let mut rules = Rules::from_reader(slice::from_raw_parts(rules, rules_length)).ok()?;
        rules.set_language(std::str::from_utf8(slice::from_raw_parts(language, language_length)).ok()?);
        Some(Checker { tokenizer, rules })
    };
    load().map_or(std::ptr::null_mut(), |checker| Box::into_raw(Box::new(checker)))
}

/// # Safety
/// The checker must be from [nlprule_load], and not be released yet.
#[no_mangle]
pub unsafe extern "C" fn nlprule_unload(checker: *mut Checker) {
    drop(Box::from_raw(checker));
}

/// Checks a text. Returns a JSON array of objects with `rule`, `start` and `end` (UTF-16 indices, as in JavaScript and
/// Kotlin), `message` and `replacements`. Null if the text is not valid UTF-8.
///
/// # Safety
/// The checker must be from [nlprule_load], and the pointer be valid for the length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_check(checker: *const Checker, text: *const u8, length: usize) -> *mut Buffer {
    let text = match std::str::from_utf8(slice::from_raw_parts(text, length)) {
        Ok(text) => text,
        Err(_) => return std::ptr::null_mut(),
    };
    let checker = &*checker;
    let index = |byte: usize| text[..byte].encode_utf16().count();
    let found = checker.rules.suggest(text, &checker.tokenizer);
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
    Buffer::new(serde_json::Value::Array(found.collect()).to_string().into_bytes())
}

/// The content of the file of a tokenizer (part 0) or of rules (1) in the form of [nlprule_unpacked], with all variants
/// of the language. [nlprule_load] can load any of them from it, so one stored copy is enough. Null if it is not valid.
///
/// # Safety
/// The pointer must be valid for the length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_unpack(file: *const u8, length: usize, part: u32) -> *mut Buffer {
    let file = slice::from_raw_parts(file, length);
    let unpack = || {
        let mut bytes = Vec::new();
        match part {
            0 => Tokenizer::from_reader(file).ok()?.to_writer_unpacked(&mut bytes).ok()?,
            _ => Rules::from_reader(file).ok()?.to_writer_unpacked(&mut bytes).ok()?,
        };
        Some(bytes)
    };
    unpack().map_or(std::ptr::null_mut(), Buffer::new)
}

/// The codes of the variants in a file of rules as a JSON array, the default one first. Null if it is not valid.
///
/// # Safety
/// The pointer must be valid for the length.
#[no_mangle]
pub unsafe extern "C" fn nlprule_variants(rules: *const u8, length: usize) -> *mut Buffer {
    match Rules::from_reader(slice::from_raw_parts(rules, length)) {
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
        let text = std::str::from_utf8(slice::from_raw_parts(text, length)).ok()?;
        let candidates = std::str::from_utf8(slice::from_raw_parts(candidates, candidates_length)).ok()?;
        detect::detect(text, candidates)
    };
    detect().map_or(std::ptr::null_mut(), |code| Buffer::new(code.as_bytes().to_vec()))
}

/// The content of the file of the tokenizer (0) or the rules (1) in a form which loads many times faster, but is larger.
/// It is meant to be stored on the device after the first start. Null if it can not be created. The rules only contain the
/// variant the checker was loaded with, see [nlprule_unpack] for all of them.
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
