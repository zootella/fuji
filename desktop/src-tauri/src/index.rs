// The index's commands: update an index of names for a folder's tree, read the update's counts while it runs, stop it, search the index, and close it; the database, the update and the search are copper's, in its index.rs.

use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use copper::index::{Found, Index, Progress};

/*
An index is a SQLite database of the names beneath a root folder, and these commands are plastic's whole use of one. Plastic says which database and which root with every call: a file's path, or blank for an index kept in memory, which a drive with no index file gets, filled by the same update and gone when this process ends. Rust keeps each one open from its first use, since opening reads the file and a search comes often, and knows nothing more about it: which drive gets a file and where, when to update and for which folder, and what a search is for are all plastic's.

An update goes through a whole tree in one call, the exception to a command taking one thing, for the reason the inventory makes its own: listing a folder takes less time than a trip across the bridge, so asking per folder would spend the update on the asking. Plastic starts one with index_update, which answers when the update ends, reads its counts with index_progress meanwhile, and stops it with index_stop. The window that started an update stops it by closing, so none runs on with no window that knows of it.
*/

type Key = (String, String); // A database and a root, which together name one open index.
struct Open { index: Arc<Index>, updater: String } // And the label of the window whose update is running over it, blank when none is, which is also what lets one update in at a time.

#[derive(Default)]
pub struct Indexes(Mutex<HashMap<Key, Open>>);
fn indexes_lock(indexes: &Indexes) -> MutexGuard<'_, HashMap<Key, Open>> { indexes.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) } // A map after a panic under its lock is still a map, as media.rs reasons.

async fn index_get(indexes: &Indexes, database: String, root: String) -> Result<Arc<Index>, String> { // The index open over this database and root, opened now if this is its first use.
	let key = (database.clone(), root.clone());
	if let Some(open) = indexes_lock(indexes).get(&key) { return Ok(open.index.clone()) }
	let index = Arc::new(crate::run_blocking(move || Index::open(&database, &root)).await?); // On the blocking pool, since opening reads the file, and outside the map's lock.
	Ok(indexes_lock(indexes).entry(key).or_insert(Open { index, updater: String::new() }).index.clone()) // Two calls that opened at once keep the first, and the second's connection closes as it drops.
}

/// Update the index for the tree under start, a folder at or beneath root, making the index match the disk, with each path in skip left out; answers the counts once the update ends, done or stopped. One update at a time over an index.
#[tauri::command]
pub async fn index_update(window: WebviewWindow, indexes: State<'_, Indexes>, database: String, root: String, start: String, skip: Vec<String>) -> Result<Progress, String> {
	let index = index_get(&indexes, database.clone(), root.clone()).await?;
	let key = (database, root);
	if let Some(open) = indexes_lock(&indexes).get_mut(&key) {
		if !open.updater.is_empty() { return Err("index: an update is already under way".into()) } // Another window's, on the Mac, where windows share this process and so this index. The label is read and written under the map's one lock, so of two that ask together one is let in, and the window that started the running update stays the one whose closing stops it.
		open.updater = window.label().to_string()
	}
	let body = index.clone();
	let result = crate::run_blocking(move || body.update(&start, &skip)).await;
	if let Some(open) = indexes_lock(&indexes).get_mut(&key) { open.updater.clear() } // The update has ended, however it ended, and the next may begin.
	result
}

/// How the update over this index is going, or how the last one went; nothing for an index not open.
#[tauri::command]
pub fn index_progress(indexes: State<'_, Indexes>, database: String, root: String) -> Option<Progress> { // Plain rather than async, so it answers at once on the window's thread, never waiting on the update's.
	indexes_lock(&indexes).get(&(database, root)).map(|open| open.index.progress())
}

/// Ask the update over this index to stop, which it does at the next name it meets.
#[tauri::command]
pub fn index_stop(indexes: State<'_, Indexes>, database: String, root: String) {
	if let Some(open) = indexes_lock(&indexes).get(&(database, root)) { open.index.stop.store(true, Relaxed) }
}

/// The names beneath start that hold the keyword, capitals and accents folded: how many, and those from offset on, at most limit of them.
#[tauri::command]
pub async fn index_find(indexes: State<'_, Indexes>, database: String, root: String, start: String, keyword: String, offset: u32, limit: u32) -> Result<Found, String> {
	let index = index_get(&indexes, database, root).await?;
	crate::run_blocking(move || index.find(&start, &keyword, offset, limit)).await
}

/// Close this index, stopping an update over it; the next call that names it opens it again. For a database whose drive has gone, and for an index in memory that is no longer wanted.
#[tauri::command]
pub fn index_close(indexes: State<'_, Indexes>, database: String, root: String) {
	if let Some(open) = indexes_lock(&indexes).remove(&(database, root)) { open.index.stop.store(true, Relaxed) } // An update still running holds the index until it ends, and the connection closes then.
}

/// The window with this label is closing: stop every update it started.
pub fn index_window_closed(app: &AppHandle, label: &str) {
	let Some(indexes) = app.try_state::<Indexes>() else { return };
	for open in indexes_lock(&indexes).values() { if open.updater == label { open.index.stop.store(true, Relaxed) } }
}
