//! Fixed EFF six-word candidate and fallible, unbiased local generation.
//!
//! Canonical text is secret. No Debug, Display, Clone, or serialization
//! implementation is provided.
use crate::invitation::{Context, Error, Scalar, entropy, password_scalar};
use pakery_core::crypto::Hash;
use pakery_crypto::Sha256Hash;
use std::sync::OnceLock;
use zeroize::Zeroizing;

pub const WORD_COUNT: usize = 6;
pub const DICTIONARY_SIZE: usize = 7776;
pub const WORDLIST_VERSION: u16 = 1;
pub const NORMALIZATION_VERSION: u16 = 1;
pub const WORDLIST_SHA256: [u8; 32] = [
    0xad, 0xdd, 0x35, 0x53, 0x65, 0x11, 0x59, 0x7a, 0x02, 0xfa, 0x0a, 0x9f, 0xf1, 0xe5, 0x28, 0x46,
    0x77, 0xb8, 0x88, 0x3b, 0x83, 0xe9, 0x86, 0xe4, 0x3f, 0x15, 0xa3, 0xdb, 0x99, 0x6b, 0x90, 0x3e,
];
const WORDLIST: &str = include_str!("../data/eff_large_v1.txt");
const MAX_INPUT: usize = 256;
const MAX_WORD_BYTES: usize = 9;
const ACCEPT_BELOW: u16 = 62208; // floor(65536 / 7776) * 7776
const MAX_DRAWS_PER_WORD: usize = 128;

/// The exact profile descriptor appended to the version-2 candidate offer.
/// Its digest is consequently included in the existing PAKE Context.
pub fn profile_bytes() -> [u8; 37] {
    let mut result = [0; 37];
    result[..2].copy_from_slice(&WORDLIST_VERSION.to_be_bytes());
    result[2..4].copy_from_slice(&NORMALIZATION_VERSION.to_be_bytes());
    result[4] = WORD_COUNT as u8;
    result[5..].copy_from_slice(&WORDLIST_SHA256);
    result
}

fn check_wordlist() -> Result<Vec<&'static str>, Error> {
    if Sha256Hash::digest(WORDLIST.as_bytes()).as_slice() != WORDLIST_SHA256 {
        return Err(Error::Password);
    }
    let mut words = Vec::with_capacity(DICTIONARY_SIZE);
    for (index, line) in WORDLIST.lines().enumerate() {
        let (code, word) = line.split_once('\t').ok_or(Error::Password)?;
        if index >= DICTIONARY_SIZE || code.len() != 5 {
            return Err(Error::Password);
        }
        let mut n = index;
        for digit in code.bytes().rev() {
            if digit != b'1' + (n % 6) as u8 {
                return Err(Error::Password);
            }
            n /= 6;
        }
        if word.is_empty()
            || word.len() > MAX_WORD_BYTES
            || !word.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
            || word.starts_with('-')
            || word.ends_with('-')
            || word.matches('-').count() > 1
            || words.last().is_some_and(|previous| *previous >= word)
        {
            return Err(Error::Password);
        }
        words.push(word);
    }
    if words.len() != DICTIONARY_SIZE {
        return Err(Error::Password);
    }
    Ok(words)
}

fn dictionary() -> Result<&'static [&'static str], Error> {
    static WORDS: OnceLock<Result<Vec<&'static str>, Error>> = OnceLock::new();
    WORDS.get_or_init(check_wordlist).as_deref().map_err(|e| *e)
}

pub struct ShortCode(Zeroizing<String>);

impl ShortCode {
    pub fn generate() -> Result<Self, Error> {
        Self::generate_with(entropy::os_fill)
    }

    fn generate_with(mut fill: impl FnMut(&mut [u8]) -> Result<(), Error>) -> Result<Self, Error> {
        let words = dictionary()?;
        let mut canonical =
            Zeroizing::new(String::with_capacity(WORD_COUNT * (MAX_WORD_BYTES + 1)));
        for index in 0..WORD_COUNT {
            let selected = draw_word(&mut fill)?;
            if index != 0 {
                canonical.push(' ');
            }
            canonical.push_str(words[selected]);
        }
        Ok(Self(canonical))
    }

    /// ASCII letters, ASCII spaces and hyphens only. Spaces are hard word
    /// boundaries. Hyphens may be intrinsic to an EFF word or separators;
    /// the input must have exactly one six-word dictionary interpretation.
    pub fn parse(input: &str) -> Result<Self, Error> {
        normalize(input, dictionary()?).map(Self)
    }

    /// Explicit secret exposure for the trusted local UI. Do not log,
    /// serialize, or place this string in an invitation offer.
    pub fn expose(&self) -> &str {
        self.0.as_str()
    }

    /// The caller must acquire the existing KSF permit first.
    pub fn scalar(&self, context: &Context) -> Result<Zeroizing<Scalar>, Error> {
        password_scalar(self.0.as_bytes(), context)
    }
}

fn draw_word(fill: &mut impl FnMut(&mut [u8]) -> Result<(), Error>) -> Result<usize, Error> {
    for _ in 0..MAX_DRAWS_PER_WORD {
        let bytes = entropy::random::<2>(&mut *fill)?;
        let value = u16::from_be_bytes(*bytes);
        if value < ACCEPT_BELOW {
            return Ok(usize::from(value) % DICTIONARY_SIZE);
        }
    }
    // Bound a defective entropy provider without falling back to biased data.
    Err(Error::Random)
}

fn normalize(input: &str, words: &[&str]) -> Result<Zeroizing<String>, Error> {
    if input.is_empty()
        || input.len() > MAX_INPUT
        || !input
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b == b' ' || b == b'-')
    {
        return Err(Error::Password);
    }
    let mut lower = Zeroizing::new(input.to_owned());
    lower.make_ascii_lowercase();
    let trimmed = lower.trim_matches(' ');
    if trimmed.is_empty()
        || trimmed
            .split(' ')
            .any(|part| part.starts_with('-') || part.ends_with('-') || part.contains("--"))
    {
        return Err(Error::Password);
    }
    let mut path = Vec::with_capacity(WORD_COUNT);
    let mut result = None;
    if !search(words, trimmed, &mut path, &mut result) {
        return Err(Error::Password);
    }
    result.ok_or(Error::Password)
}

// Each recursion consumes one word, with at most nine ASCII bytes and
// at most six levels. Stop as soon as a second interpretation is found.
// Only the first canonical secret is allocated; rejected copies zeroize.
fn search<'a>(
    words: &[&str],
    rest: &'a str,
    path: &mut Vec<&'a str>,
    result: &mut Option<Zeroizing<String>>,
) -> bool {
    if rest.is_empty() {
        if path.len() == WORD_COUNT {
            if result.is_some() {
                return false;
            }
            *result = Some(Zeroizing::new(path.join(" ")));
        }
        return true;
    }
    if path.len() == WORD_COUNT {
        return true;
    }
    let segment = rest.split_once(' ').map_or(rest, |(word, _)| word);
    for end in 1..=segment.len().min(MAX_WORD_BYTES) {
        if end < segment.len() && segment.as_bytes()[end] != b'-' {
            continue;
        }
        let candidate = &rest[..end];
        if words.binary_search(&candidate).is_err() {
            continue;
        }
        let after = &rest[end..];
        let next = after
            .strip_prefix('-')
            .unwrap_or_else(|| after.trim_start_matches(' '));
        path.push(candidate);
        let unique = search(words, next, path, result);
        path.pop();
        if !unique {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests;
