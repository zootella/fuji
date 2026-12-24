// Names: one name in a folder as an index keeps it, how a name folds for a search, and how a folder's listing differs from the rows an index holds for it; copper's index.rs keeps the rows and runs the update and the search over these.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use unicode_normalization::UnicodeNormalization;

/*
A name on a disk is not always text. Linux lets a name be any bytes but a slash and a zero, and a file saved under an older encoding has bytes that are no UTF-8; Windows keeps a name as 16-bit units and never checks that a pair of them is whole. The Mac's own file systems refuse both. Rust's ordinary string holds only text, so a name goes one of two ways here: as its text, unchanged, which is nearly every name there is, or as the units the disk holds, exactly, behind a first byte that says which kind of unit they are, so an index written on one platform shows the name the same on another. An index loses nothing either way. What JavaScript can do with a name that is no text is less, since its strings are text too: such a name is shown with the replacement mark where it breaks, and a search finds it by the rest.
*/
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Name {
	Text(String), // A name that is text, as the disk has it, in whichever of unicode's forms the disk kept.
	Raw(Vec<u8>), // A name that is not: RAW_BYTES and then the name's bytes, as the Mac and Linux hand one over, or RAW_WIDE and then its 16-bit units, each low byte first, as Windows does.
}
#[cfg(not(windows))]
const RAW_BYTES: u8 = b'8'; // Windows never writes this one, since its raw names are wide, and so compiles it out; shown reads it on every platform, as any first byte that is not RAW_WIDE.
const RAW_WIDE: u8 = b'W';

impl Name {
	pub fn from_os(name: &OsStr) -> Name {
		match name.to_str() { Some(text) => Name::Text(text.to_string()), None => Name::Raw(raw(name)) }
	}
	/// The name as text to show and to fold, with the replacement mark wherever a raw name is not text.
	pub fn shown(&self) -> String {
		match self {
			Name::Text(text) => text.clone(),
			Name::Raw(raw) => match raw.split_first() {
				Some((&RAW_WIDE, units)) => String::from_utf16_lossy(&units.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect::<Vec<u16>>()),
				Some((_, bytes)) => String::from_utf8_lossy(bytes).into_owned(),
				None => String::new(),
			},
		}
	}
}
#[cfg(unix)]
fn raw(name: &OsStr) -> Vec<u8> { use std::os::unix::ffi::OsStrExt; std::iter::once(RAW_BYTES).chain(name.as_bytes().iter().copied()).collect() }
#[cfg(windows)]
fn raw(name: &OsStr) -> Vec<u8> { use std::os::windows::ffi::OsStrExt; std::iter::once(RAW_WIDE).chain(name.encode_wide().flat_map(u16::to_le_bytes)).collect() }
#[cfg(not(any(unix, windows)))]
fn raw(name: &OsStr) -> Vec<u8> { std::iter::once(RAW_BYTES).chain(name.to_string_lossy().bytes()).collect() }

/// A name or a keyword folded for a search, so two that differ only by capitals or by accents fold to the same text: lowercased, each letter split from its accent marks, and the marks dropped.
pub fn fold(name: &str) -> String {
	if name.is_ascii() { return name.to_ascii_lowercase() } // Nearly every name, by the short road: plain ASCII has no accents to split.
	name.chars().flat_map(char::to_lowercase).nfd().filter(|c| !accent(*c)).collect() // Lowercased first, since a capital can lowercase into a letter and a mark, as the Turkish İ does; then unicode's canonical decomposition, which splits é into e and an acute accent however the disk wrote it; then the accents dropped.
}
fn accent(c: char) -> bool { ('\u{0300}'..='\u{036F}').contains(&c) } // Unicode's block of combining diacritical marks, the accents of Latin, Greek and Cyrillic letters, and nothing more: the marks of other scripts make a different letter rather than accent one, as the voicing mark that makes が from か does, so they stay, still split from their letters the same way in a name and in a keyword.

pub struct Changes {
	pub add: Vec<usize>, // The listing's entries the rows lack, by their place in the listing.
	pub remove: Vec<i64>, // The rows the listing lacks, by their id, in order.
	pub keep: Vec<(usize, i64)>, // The entries a row already holds, each with that row's id.
}

/// How a folder's listing differs from the rows an index holds for that folder. An entry is a name and a kind, a row is an id, a name and a kind, and an entry and a row are the same thing when both match, so a name that was a file and is now a folder is a row to remove and an entry to add. A name the rows hold twice keeps its first row and removes the rest, and a name the listing holds twice counts once.
pub fn differ(listing: &[(Name, u8)], rows: &[(i64, Name, u8)]) -> Changes {
	let mut held: HashMap<&Name, (i64, u8)> = HashMap::new();
	let mut changes = Changes { add: Vec::new(), remove: Vec::new(), keep: Vec::new() };
	for (id, name, kind) in rows {
		if held.contains_key(name) { changes.remove.push(*id) } else { held.insert(name, (*id, *kind)); }
	}
	let mut met: HashSet<&Name> = HashSet::new();
	for (place, (name, kind)) in listing.iter().enumerate() {
		if !met.insert(name) { continue }
		match held.remove(name) {
			Some((id, was)) if was == *kind => changes.keep.push((place, id)),
			Some((id, _)) => { changes.remove.push(id); changes.add.push(place) }
			None => changes.add.push(place),
		}
	}
	changes.remove.extend(held.into_values().map(|(id, _)| id));
	changes.remove.sort_unstable();
	changes
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::arithmetic_side_effects, clippy::panic)] // A test may index, unwrap and add: a mistake in one fails the test, which is what a test is for.
mod tests {
	use super::*;

	#[test]
	fn a_name_folds_to_what_a_person_would_type_for_it() {
		let rows: &[(&str, &str)] = &[
			("Fuji", "fuji"),
			("IMG_0412.JPG", "img_0412.jpg"),
			("CAFÉ", "cafe"), // é as one character, U+00E9 once lowercased.
			("cafe\u{301}", "cafe"), // é as an e and a combining acute accent, the form the Mac's older file system wrote.
			("Über", "uber"),
			("São Paulo", "sao paulo"),
			("piñata", "pinata"),
			("Ünïcödé.Png", "unicode.png"),
			("garçon", "garcon"),
			("İstanbul", "istanbul"), // The Turkish dotted capital lowercases to an i and a combining dot, which is dropped.
			("ı", "ı"), // And the dotless i has no accent to drop, so it stays itself and matches only as typed.
			("straße", "straße"), // ß is a letter of its own.
			("Ёлка", "елка"), // Cyrillic's accents fold the same way.
			("", ""),
		];
		let wrong: Vec<String> = rows.iter().filter(|(name, folded)| fold(name) != *folded).map(|(name, folded)| format!("{name}: {:?} against {folded:?}", fold(name))).collect();
		assert!(wrong.is_empty(), "{}", wrong.join("\n"));
	}

	#[test]
	fn a_mark_that_makes_another_letter_stays() { // が is か with a voicing mark, a different sound, so the two do not match each other, while が written as one character and as two folds to the same text.
		assert_eq!(fold("が"), fold("か\u{3099}"));
		assert_ne!(fold("が"), fold("か"));
		assert_eq!(fold("フジ"), fold("フシ\u{3099}"));
	}

	#[cfg(unix)]
	#[test]
	fn a_name_that_is_not_text_is_kept_exactly_and_shown_with_the_replacement_mark() {
		use std::os::unix::ffi::OsStrExt;
		let name = Name::from_os(OsStr::from_bytes(b"caf\xE9.jpg")); // é as Latin-1 wrote it, one byte that is no UTF-8.
		assert_eq!(name, Name::Raw(b"8caf\xE9.jpg".to_vec()));
		assert_eq!((name.shown().as_str(), fold(&name.shown()).as_str()), ("caf\u{FFFD}.jpg", "caf\u{FFFD}.jpg"));
		assert_eq!(Name::from_os(OsStr::new("café.jpg")), Name::Text("café.jpg".into()));
	}

	#[test]
	fn a_raw_name_shows_the_same_on_every_platform() { // The first byte says which units follow, so an index written on Windows reads the same on the Mac: here an A, half a pair that is no character, and a B, as Windows' units.
		let wide = Name::Raw(vec![b'W', 0x41, 0x00, 0x00, 0xD8, 0x42, 0x00]);
		assert_eq!(wide.shown(), "A\u{FFFD}B");
		assert_eq!(Name::Raw(vec![b'8', b'a', 0xFF]).shown(), "a\u{FFFD}");
		assert_eq!(Name::Raw(vec![]).shown(), "");
	}

	fn text(name: &str) -> Name { Name::Text(name.into()) }

	#[test]
	fn a_listing_against_its_rows() {
		let listing = [(text("a.jpg"), 0), (text("new.jpg"), 0), (text("was-a-file"), 1), (text("folder"), 1)];
		let rows = [(10, text("a.jpg"), 0), (11, text("gone.jpg"), 0), (12, text("was-a-file"), 0), (13, text("folder"), 1)];
		let changes = differ(&listing, &rows);
		assert_eq!((changes.add, changes.remove, changes.keep), (vec![1, 2], vec![11, 12], vec![(0, 10), (3, 13)])); // new.jpg is new; gone.jpg is gone; was-a-file changed kind, so its row goes and the entry is added; the rest stand.
	}

	#[test]
	fn nothing_and_everything() {
		let listing = [(text("a"), 0), (text("b"), 1)];
		let rows = [(1, text("a"), 0), (2, text("b"), 1)];
		let same = differ(&listing, &rows);
		assert_eq!((same.add.len(), same.remove.len(), same.keep), (0, 0, vec![(0, 1), (1, 2)]));
		let emptied = differ(&[], &rows);
		assert_eq!((emptied.add.len(), emptied.remove, emptied.keep.len()), (0, vec![1, 2], 0));
		let filled = differ(&listing, &[]);
		assert_eq!((filled.add, filled.remove.len(), filled.keep.len()), (vec![0, 1], 0, 0));
	}

	#[test]
	fn a_name_held_twice_keeps_one_row() { // Two processes that each added a folder's names leave every name twice; the next comparison removes the second of each.
		let listing = [(text("a"), 0), (text("a"), 0)];
		let rows = [(5, text("a"), 0), (6, text("a"), 0), (7, text("A"), 0)];
		let changes = differ(&listing, &rows);
		assert_eq!((changes.add.len(), changes.remove, changes.keep), (0, vec![6, 7], vec![(0, 5)])); // Names compare exactly, so A is another name, and gone.
	}

	#[test]
	fn text_and_raw_are_different_names() {
		let listing = [(Name::Raw(b"8a".to_vec()), 0)];
		let rows = [(1, text("8a"), 0)];
		let changes = differ(&listing, &rows);
		assert_eq!((changes.add, changes.remove), (vec![0], vec![1]));
	}
}
