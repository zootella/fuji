// Hiding: a file or a folder marked hidden where a platform keeps a mark for that apart from the name; brass's disk.rs holds the command.

/*
On the Mac and Linux a name that begins with a dot is hidden, so whoever names a file hides it, and there is nothing here to do. Windows hides nothing by its name: a file or a folder is hidden by an attribute kept beside its name, which Explorer and dir leave out of a listing unless the user asks to see hidden items. The standard library reads that attribute and offers no way to set it, and CreateDirectoryW takes none either, so a folder is made first and marked after, with SetFileAttributesW.

The attribute is the only thing the call changes. It is given every attribute the path already has with hidden added, since SetFileAttributesW replaces the whole set, and it touches nothing inside a folder: the files in a hidden folder keep their own attributes, and are out of sight only because the folder is.
*/

/// Mark the file or folder at path hidden, on Windows; on the Mac and Linux, where the name alone hides, this does nothing and answers Ok. A path already hidden stays as it is.
pub fn hide(path: &str) -> Result<(), String> { platform::hide(path) }

#[cfg(target_os = "windows")]
mod platform {
	use std::os::windows::fs::MetadataExt;
	use windows::core::HSTRING;
	use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_FLAGS_AND_ATTRIBUTES};

	pub fn hide(path: &str) -> Result<(), String> {
		let fail = |e: &dyn std::fmt::Display| format!("hide: {path}: {e}");
		let held = std::fs::symlink_metadata(path).map_err(|e| fail(&e))?.file_attributes(); // The path's own attributes, a link's rather than what it names, read the safe way.
		if held & FILE_ATTRIBUTE_HIDDEN.0 != 0 { return Ok(()) }
		unsafe { SetFileAttributesW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(held | FILE_ATTRIBUTE_HIDDEN.0)) }.map_err(|e| fail(&e)) // Windows takes the path's forward slashes as it takes backslashes.
	}
}

#[cfg(not(target_os = "windows"))]
mod platform {
	pub fn hide(_: &str) -> Result<(), String> { Ok(()) }
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Tree(std::path::PathBuf); // A folder of one test's own under the system's temporary folder, removed when the test ends.
	impl Tree {
		fn new(name: &str) -> Tree { let path = std::env::temp_dir().join(format!("copper-hide-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&path); std::fs::create_dir_all(&path).unwrap(); Tree(path) }
		fn text(&self, relative: &str) -> String { self.0.join(relative).to_string_lossy().replace('\\', "/") } // The path as JavaScript would send it.
	}
	impl Drop for Tree { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

	#[cfg(target_os = "windows")]
	fn attributes(path: &str) -> u32 { use std::os::windows::fs::MetadataExt; std::fs::metadata(path).unwrap().file_attributes() }
	#[cfg(target_os = "windows")]
	const HIDDEN: u32 = 0x2; // FILE_ATTRIBUTE_HIDDEN, as winnt.h gives it, written out so the test does not take its answer from the code it tests.
	#[cfg(target_os = "windows")]
	const DIRECTORY: u32 = 0x10; // FILE_ATTRIBUTE_DIRECTORY.
	#[cfg(target_os = "windows")]
	const READONLY: u32 = 0x1; // FILE_ATTRIBUTE_READONLY.

	#[test]
	#[cfg(target_os = "windows")]
	fn a_hidden_folder_is_hidden_and_still_a_folder_and_what_is_inside_it_is_as_it_was() {
		let t = Tree::new("folder");
		std::fs::create_dir(t.text("kept")).unwrap();
		std::fs::write(t.text("kept/inside.txt"), "inside").unwrap();
		let before = attributes(&t.text("kept/inside.txt"));
		hide(&t.text("kept")).unwrap();
		assert_eq!(attributes(&t.text("kept")) & (HIDDEN | DIRECTORY), HIDDEN | DIRECTORY);
		assert_eq!(attributes(&t.text("kept/inside.txt")), before); // The file inside is not marked, only out of sight with its folder.
		assert_eq!(std::fs::read_to_string(t.text("kept/inside.txt")).unwrap(), "inside");
		hide(&t.text("kept")).unwrap(); // And hiding it again changes nothing.
		assert_eq!(attributes(&t.text("kept")) & (HIDDEN | DIRECTORY), HIDDEN | DIRECTORY);
	}

	#[test]
	#[cfg(target_os = "windows")]
	fn hiding_keeps_the_attributes_a_file_already_has() {
		let t = Tree::new("kept-attributes");
		std::fs::write(t.text("locked.txt"), "locked").unwrap();
		let mut permissions = std::fs::metadata(t.text("locked.txt")).unwrap().permissions();
		permissions.set_readonly(true);
		std::fs::set_permissions(t.text("locked.txt"), permissions.clone()).unwrap();
		hide(&t.text("locked.txt")).unwrap();
		assert_eq!(attributes(&t.text("locked.txt")) & (HIDDEN | READONLY), HIDDEN | READONLY);
		#[allow(clippy::permissions_set_readonly_false)]
		permissions.set_readonly(false); // So the tree can be removed.
		std::fs::set_permissions(t.text("locked.txt"), permissions).unwrap();
	}

	#[test]
	#[cfg(target_os = "windows")]
	fn a_path_that_is_not_there_is_an_error() {
		let t = Tree::new("missing");
		assert!(hide(&t.text("nowhere")).unwrap_err().starts_with("hide: "));
	}

	#[test]
	#[cfg(not(target_os = "windows"))]
	fn where_a_name_hides_there_is_nothing_to_do_and_the_folder_is_as_it_was() {
		let t = Tree::new("elsewhere");
		std::fs::create_dir(t.text(".kept")).unwrap();
		hide(&t.text(".kept")).unwrap();
		assert!(std::fs::metadata(t.text(".kept")).unwrap().is_dir());
	}
}
