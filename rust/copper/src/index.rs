// An index of the names in a folder tree, kept in a SQLite database: an update that makes the index match the disk, and a search for the names beneath a folder that hold a keyword; brass's index.rs holds the commands over these.

use rusqlite::config::DbConfig;
use rusqlite::types::{Value, ValueRef};
use rusqlite::{Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use steel::name::{differ, fold, Name};
use steel::walk::{Item, Kind, Walk};

/*
An index of names. The database holds a row for every name beneath a root folder: a number of its own, its parent folder's number, what kind of thing it is, its name as the disk has it, and its name folded for a search. No row holds a path. A path is made when one is wanted, by following parents up to the root, so renaming a folder changes one row and leaves every row beneath it true, which is how a file system keeps its own tree. A name is judged by itself in a search, so a search reads names and never paths, and it reaches only the rows beneath the folder it starts from by following parents down.

The update is the one thing that writes. It goes through a folder's tree with steel's walker, and for each folder it enters it compares the folder's listing with the rows that have the folder for their parent, adds the names that are new and removes the rows whose names are gone, each with every row beneath it. A row that still matches is left as it is, with its number, so whatever is one day kept beside a row stays with it. Building an index and bringing one up to date are that same pass, over an index that holds nothing and over one that holds nearly everything. An update lists every folder beneath its start every time and trusts nothing else about what changed: no file system's change journal, no folder's date, no memory of its own last pass.

More than one process can hold the same database file, each with its own connection, and they never speak: SQLite takes turns between them with the file's locks. An update stays inside a write transaction from its first folder to its last, committing every COMMIT_EVERY, so a folder's rows are read and corrected in one step no other process can come between, and another process's update waits at most that long for its turn. A search in another process reads while an update here writes, since the file is in write-ahead logging mode. Inside one process the update and the searches share one connection behind a lock, which the update takes a folder at a time, so a search waits for a folder and no longer, and sees the update's rows as it goes.

A database file comes from wherever its drive has been, so it is bytes nobody vouched for, and open sets what SQLite's own guide for such a file asks. The queries hold the rest: a row's parent could be made to lead around a loop, so the pass down keeps no folder twice and the way up stops at a ceiling of steps. A database with no file behind it, kept in memory, serves a drive that has no index: the same update fills it and the same search reads it, and nothing is saved.
*/

const FORMAT: i64 = 1; // The version of the rows below, kept in the file as SQLite's user_version; a file that says another is left as it is.
const ROOT: i64 = 1; // The row that stands for the root folder, which has no name and no parent.
const COMMIT_EVERY: Duration = Duration::from_millis(500); // How long an update writes before it commits: a commit flushes to the drive, tens of milliseconds on a spinning disk, so one a folder would cost a large drive hours, and one this often costs nothing a person could see while another process waits no longer than this to write.
const WAIT: Duration = Duration::from_secs(30); // How long a statement waits on another process's lock before it gives up.
const SETTLE_AGAIN: Duration = Duration::from_millis(10); // How long a connection turned away while it opens a file waits before it tries again.
const STEPS: usize = 4096; // The most parents followed up from a row to make its path, far past any real depth: the ceiling a loop of parents in a file nobody vouched for stops at.

const CREATE: &str = "
	CREATE TABLE meta (key TEXT PRIMARY KEY, value) WITHOUT ROWID;
	CREATE TABLE node (id INTEGER PRIMARY KEY, parent INTEGER NOT NULL, kind INTEGER NOT NULL, name NOT NULL, fold TEXT NOT NULL);
	CREATE INDEX node_parent ON node (parent, kind);
	INSERT INTO node (id, parent, kind, name, fold) VALUES (1, 0, 1, '', '');
"; // The name column is text for a name that is text and a blob for one that is not, as steel's Name keeps them; the index on parent is what an update reads a folder's rows through and what a search goes down by, with kind beside it so going down reads the index alone.
const BENEATH: &str = "WITH RECURSIVE beneath(id) AS (VALUES(?1) UNION SELECT n.id FROM node n JOIN beneath b ON n.parent = b.id WHERE n.kind = 1)"; // A folder and every folder beneath it, by following parents down; UNION keeps each once, so rows made to lead around a loop end the pass rather than keeping it going.
fn sql_folders() -> String { format!("{BENEATH} SELECT count(*) FROM beneath") }
fn sql_count(id: i64) -> String { format!("SELECT count(*) FROM {} AND instr(n.fold, ?2) > 0", sql_names(id)) }
fn sql_screenful(id: i64) -> String { format!("SELECT n.id, n.kind FROM {} AND instr(n.fold, ?2) > 0 LIMIT ?3 OFFSET ?4", sql_names(id)) }
fn sql_names(id: i64) -> String { // The rows a search reads: those beneath a folder, reached by going down from it, or beneath the root, where that is every row but the root's own and reading the table from end to end is twice as quick as going down through all of it, measured at five million rows.
	if id == ROOT { "node n WHERE n.id != ?1".into() } else { format!("node n JOIN ({BENEATH} SELECT id FROM beneath) b ON n.parent = b.id WHERE 1") }
}
const TREE: &str = "WITH RECURSIVE tree(id) AS (VALUES(?1) UNION SELECT n.id FROM node n JOIN tree t ON n.parent = t.id)"; // A row and every row beneath it, whatever its kind.

fn code(kind: Kind) -> u8 { // A kind as a row keeps it; the numbers are the file's, so one never changes its meaning.
	match kind { Kind::File => 0, Kind::Folder => 1, Kind::Link => 2, Kind::Pipe => 3, Kind::Socket => 4, Kind::Device => 5, Kind::Cloud => 6, Kind::Reparse => 7, Kind::Unreachable => 8, Kind::Mount => 9, Kind::Seen => 10, Kind::Refused => 11 }
}
fn kind_of(code: u8) -> Kind {
	match code { 0 => Kind::File, 1 => Kind::Folder, 2 => Kind::Link, 3 => Kind::Pipe, 4 => Kind::Socket, 5 => Kind::Device, 6 => Kind::Cloud, 7 => Kind::Reparse, 8 => Kind::Unreachable, 9 => Kind::Mount, 10 => Kind::Seen, _ => Kind::Refused }
}
const FOLDER: u8 = 1;
fn stands_for_folder(kind: u8) -> bool { matches!(kind_of(kind), Kind::Mount | Kind::Seen | Kind::Refused) } // What a folder in a listing turned out to be when the update reached it and did not enter; the next listing names it a folder again, and its row is the same row.

pub struct Index { // One database open in this process, and the counts of the update over it, written by the update's thread and read from the window's.
	db: Mutex<Connection>,
	root: PathBuf, // The folder the root row stands for; every path in or out begins with it.
	updating: AtomicBool,
	pub stop: AtomicBool, // The commands in brass set it, and the update reads it before every name it meets.
	folders: AtomicU64, // Folders the update entered and compared.
	names: AtomicU64, // Names the update met in those folders' listings.
	added: AtomicU64, // Rows the update added.
	removed: AtomicU64, // Rows the update removed, those beneath a removed folder among them.
	refused: AtomicU64, // Folders and entries the system would not list or describe.
	expect: AtomicU64, // How many folders the index held beneath the start as the update began, the start among them: what folders is going toward, as near as the index knew.
	done: AtomicBool, // The update reached the end of the tree.
	path: Mutex<String>, // The folder the update is comparing.
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Progress {
	folders: u64,
	names: u64,
	added: u64,
	removed: u64,
	refused: u64,
	expect: u64,
	path: String,
	updating: bool,
	stopped: bool,
	done: bool,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Hit {
	pub path: String, // With forward slashes, beginning with the root as it was given.
	pub kind: Kind,
}

#[derive(Serialize, Debug)]
pub struct Found {
	pub count: u64, // How many names beneath the start hold the keyword.
	pub hits: Vec<Hit>, // The ones asked for, from offset on, at most limit of them.
}

impl Index {
	/// Open the index of the tree under root in the database file at this path, made if it is not there, in a folder that is; or with a blank path, an index kept in memory, which holds nothing as it opens and saves nothing. A file that holds anything but an index of this version is refused and left as it is.
	pub fn open(database: &str, root: &str) -> Result<Index, String> {
		let fail = |e: &dyn std::fmt::Display| format!("index: {}: {e}", if database.is_empty() { "in memory" } else { database });
		let db = if database.is_empty() { Connection::open_in_memory() } else { Connection::open(database) }.map_err(|e| fail(&e))?;
		settle(&db, !database.is_empty()).map_err(|e| fail(&e))?;
		Ok(Index { db: Mutex::new(db), root: PathBuf::from(root), updating: AtomicBool::new(false), stop: AtomicBool::new(false), folders: AtomicU64::new(0), names: AtomicU64::new(0), added: AtomicU64::new(0), removed: AtomicU64::new(0), refused: AtomicU64::new(0), expect: AtomicU64::new(0), done: AtomicBool::new(false), path: Mutex::new(String::new()) })
	}

	fn lock(&self) -> MutexGuard<'_, Connection> { self.db.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) } // A connection after a panic under its lock is still a connection, and SQLite rolls back what was left half done.

	pub fn progress(&self) -> Progress {
		Progress {
			folders: self.folders.load(Relaxed),
			names: self.names.load(Relaxed),
			added: self.added.load(Relaxed),
			removed: self.removed.load(Relaxed),
			refused: self.refused.load(Relaxed),
			expect: self.expect.load(Relaxed),
			path: self.path.lock().map(|path| path.clone()).unwrap_or_default(),
			updating: self.updating.load(Relaxed),
			stopped: self.stop.load(Relaxed),
			done: self.done.load(Relaxed),
		}
	}

	fn relative(&self, path: &str) -> Result<Vec<Name>, String> { // The names from the root down to a path at or beneath it.
		let below = Path::new(path).strip_prefix(&self.root).map_err(|_| format!("index: {path} is not beneath {}", self.root.display()))?;
		below.components().map(|part| match part { Component::Normal(name) => Ok(Name::from_os(name)), _ => Err(format!("index: {path} is not a plain path beneath {}", self.root.display())) }).collect()
	}

	/// Update the index for the tree under start, a folder at or beneath the root: go through it until it ends or stop is set, making the index match the disk a folder at a time, and answer the counts. Each path in skip is left out with everything beneath it, as though it were not there. A start that is missing or will not list is an error, and the index stays as it was. One update at a time: a second is refused while the first runs.
	pub fn update(&self, start: &str, skip: &[String]) -> Result<Progress, String> {
		if self.updating.swap(true, Relaxed) { return Err("index: an update is already under way".into()) }
		for count in [&self.folders, &self.names, &self.added, &self.removed, &self.refused, &self.expect] { count.store(0, Relaxed) }
		self.stop.store(false, Relaxed); self.done.store(false, Relaxed);
		let ran = self.update_run(start, skip);
		self.updating.store(false, Relaxed);
		ran.map(|()| self.progress())
	}

	fn update_run(&self, start: &str, skip: &[String]) -> Result<(), String> {
		let fail = |e: rusqlite::Error| format!("index: {start}: {e}");
		let names = self.relative(start)?;
		let skip: HashSet<PathBuf> = skip.iter().map(PathBuf::from).collect();
		let mut items = steel::walk::walk(start);
		let Some(first) = items.next() else { return Err(format!("index: {start}: nothing there")) };
		if first.kind != Kind::Folder { return Err(format!("index: {start}: {}", if first.error.is_empty() { format!("{:?}", first.kind) } else { first.error })) } // The update answers here, before it touches a row, so a drive that has gone away leaves its index whole.
		let begun = {
			let db = self.lock();
			db.execute_batch("BEGIN IMMEDIATE").and_then(|()| {
				let id = ensure(&db, &names)?;
				self.expect.store(db.query_row(&sql_folders(), [id], |row| row.get::<_, i64>(0))? as u64, Relaxed);
				Ok(id)
			})
		};
		let passed = begun.and_then(|start_id| self.update_pass(&mut items, first, start_id, &skip).map(|_| ()));
		let db = self.lock();
		if !db.is_autocommit() { db.execute_batch("COMMIT").map_err(fail)? } // Whatever the update corrected stays, when it finished, when it was stopped, and when it met an error: each folder's correction is whole by itself.
		passed.map_err(fail)
	}

	fn update_pass(&self, items: &mut Walk, first: Item, start_id: i64, skip: &HashSet<PathBuf>) -> rusqlite::Result<bool> { // Every item the walker hands over, and whether the update reached the tree's end.
		let mut pending: HashMap<PathBuf, (i64, u8)> = HashMap::new(); // The folders a listing named that the update has not reached yet, each with its row's id and the kind its row holds.
		pending.insert(first.path.clone(), (start_id, FOLDER));
		let mut committed = Instant::now();
		let mut item = first;
		loop {
			if self.stop.load(Relaxed) { return Ok(false) }
			match item.kind {
				Kind::File => {} // correct compared a folder's files along with the folder, from its whole listing.
				Kind::Folder => if let Some((id, held)) = pending.remove(&item.path) { // The walker entered it; a folder that is not pending is one left out, or beneath one.
					if let Ok(mut path) = self.path.lock() { *path = say(&item.path) }
					let db = self.lock();
					if held != FOLDER { db.prepare_cached("UPDATE node SET kind = 1 WHERE id = ?1")?.execute([id])?; }
					self.correct(&db, id, &item.path, items, skip, &mut pending)?;
					self.folders.fetch_add(1, Relaxed);
					if committed.elapsed() >= COMMIT_EVERY { db.execute_batch("COMMIT; BEGIN IMMEDIATE")?; committed = Instant::now() }
				},
				kind => if let Some((id, held)) = pending.remove(&item.path) { // A folder a listing named that the update then did not enter: on another drive, walked already, or refusing to list. Its row says which, and holds nothing beneath it.
					let db = self.lock();
					if held != code(kind) { db.prepare_cached("UPDATE node SET kind = ?2 WHERE id = ?1")?.execute((id, code(kind)))?; }
					let gone = db.prepare_cached(&format!("{TREE} DELETE FROM node WHERE id IN tree AND id != ?1"))?.execute([id])?;
					self.removed.fetch_add(gone as u64, Relaxed);
					if kind == Kind::Refused { self.refused.fetch_add(1, Relaxed); }
				},
			}
			match items.next() { Some(next) => item = next, None => { self.done.store(true, Relaxed); return Ok(true) } }
		}
	}

	fn correct(&self, db: &Connection, id: i64, folder: &Path, items: &Walk, skip: &HashSet<PathBuf>, pending: &mut HashMap<PathBuf, (i64, u8)>) -> rusqlite::Result<()> { // One folder: its listing against its rows, the new names added and the rows whose names are gone removed.
		let (mut listing, mut paths, mut whole) = (Vec::new(), Vec::new(), true);
		for child in items.entered() {
			if child.path == folder { whole = false; self.refused.fetch_add(1, Relaxed); continue } // The walker's word that the listing broke off partway, so the names after it are unknown rather than gone, and the update removes no row for being missing.
			if skip.contains(&child.path) { continue }
			let Some(name) = child.path.file_name() else { continue };
			if child.kind == Kind::Refused { self.refused.fetch_add(1, Relaxed); }
			listing.push((Name::from_os(name), code(child.kind)));
			paths.push(&child.path);
		}
		self.names.fetch_add(listing.len() as u64, Relaxed);
		let mut held: HashMap<i64, u8> = HashMap::new(); // Each row's kind as the row holds it.
		let rows: Vec<(i64, Name, u8)> = db.prepare_cached("SELECT id, name, kind FROM node WHERE parent = ?1")?.query_map([id], |row| Ok((row.get::<_, i64>(0)?, name_of(row.get_ref(1)?), row.get::<_, u8>(2)?)))?.collect::<rusqlite::Result<_>>()?;
		let rows: Vec<(i64, Name, u8)> = rows.into_iter().map(|(id, name, kind)| { held.insert(id, kind); (id, name, if stands_for_folder(kind) { FOLDER } else { kind }) }).collect();
		let changes = differ(&listing, &rows);
		if whole {
			let mut remove = db.prepare_cached(&format!("{TREE} DELETE FROM node WHERE id IN tree"))?;
			for id in &changes.remove { self.removed.fetch_add(remove.execute([id])? as u64, Relaxed); }
		}
		let mut insert = db.prepare_cached("INSERT INTO node (parent, kind, name, fold) VALUES (?1, ?2, ?3, ?4)")?;
		for place in changes.add {
			let (Some((name, kind)), Some(path)) = (listing.get(place), paths.get(place)) else { continue };
			insert.execute((id, kind, value_of(name), fold(&name.shown())))?;
			self.added.fetch_add(1, Relaxed);
			if *kind == FOLDER { pending.insert(path.to_path_buf(), (db.last_insert_rowid(), FOLDER)); }
		}
		for (place, row) in changes.keep {
			let (Some((_, kind)), Some(path)) = (listing.get(place), paths.get(place)) else { continue };
			if *kind == FOLDER { pending.insert(path.to_path_buf(), (row, held.get(&row).copied().unwrap_or(FOLDER))); }
		}
		Ok(())
	}

	/// The names beneath start that hold the keyword, each judged by itself with capitals and accents folded: how many there are, and those from offset on, at most limit of them, each as its path and its kind. The start itself is not among them. A start the index holds no row for answers none.
	pub fn find(&self, start: &str, keyword: &str, offset: u32, limit: u32) -> Result<Found, String> {
		let fail = |e: rusqlite::Error| format!("index: {start}: {e}");
		let names = self.relative(start)?;
		let needle = fold(keyword);
		let db = self.lock();
		let Some(id) = lookup(&db, &names).map_err(fail)? else { return Ok(Found { count: 0, hits: Vec::new() }) };
		let found: Vec<(i64, u8)> = if limit == 0 { Vec::new() } else { db.prepare_cached(&sql_screenful(id)).and_then(|mut screenful| screenful.query_map((id, &needle, limit, offset), |row| Ok((row.get(0)?, row.get(1)?)))?.collect()).map_err(fail)? };
		let count = if !found.is_empty() && found.len() < limit as usize {
			u64::from(offset).saturating_add(found.len() as u64) // A screenful that came back short reached the last name, so it has counted them all, and the names are passed once: a pass took most of a second over five million names on the Windows 10 box, and a keyword with few results would otherwise pay for it twice.
		} else {
			db.prepare_cached(&sql_count(id)).and_then(|mut counting| counting.query_row((id, &needle), |row| row.get::<_, i64>(0))).map_err(fail)? as u64 // A full screenful stopped as soon as it was full, which costs little, and an empty one says nothing of how many came before it, so the count is a pass of its own.
		};
		let mut hits = Vec::new();
		for (id, kind) in found { hits.push(Hit { path: self.path_of(&db, id).map_err(fail)?, kind: kind_of(kind) }) }
		Ok(Found { count, hits })
	}

	fn path_of(&self, db: &Connection, id: i64) -> rusqlite::Result<String> { // A row's path: its name and its parents' names up to the root, under the root as it was given.
		let mut up = db.prepare_cached("SELECT parent, name FROM node WHERE id = ?1")?;
		let (mut at, mut names) = (id, Vec::new());
		for _ in 0..STEPS {
			if at == ROOT { break }
			let Some((parent, name)) = up.query_row([at], |row| Ok((row.get::<_, i64>(0)?, name_of(row.get_ref(1)?)))).optional()? else { break };
			names.push(name.shown());
			at = parent;
		}
		names.reverse();
		Ok(format!("{}/{}", say(&self.root).trim_end_matches('/'), names.join("/")))
	}
}

fn settle(db: &Connection, file: bool) -> Result<(), String> { // A connection made ready: the settings for a file nobody vouched for, a look at what the file holds before anything is written to it, and the tables made in a new one.
	let fail = |e: rusqlite::Error| e.to_string();
	db.busy_timeout(WAIT).map_err(fail)?;
	db.set_db_config(DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true).map_err(fail)?; // What SQLite's guide asks of a program that opens a database it did not make: no statement may change the file's own bookkeeping,
	db.set_db_config(DbConfig::SQLITE_DBCONFIG_TRUSTED_SCHEMA, false).map_err(fail)?; // nothing the file's schema names is run on its say-so,
	db.execute_batch("PRAGMA cell_size_check = ON").map_err(fail)?; // and a part of the file whose cells do not fit it is caught as it is read.
	let began = Instant::now();
	loop { // Several connections can open a new file in the same moment, a search's and an update's or two processes', and SQLite turns all but one away from some of the steps below at once, without the wait busy_timeout sets: seen on Windows, where the others answered that the database is locked within milliseconds. Every step is safe to make again, so one turned away starts over, until WAIT has passed.
		match settle_file(db, file) {
			Ok(None) => return Ok(()),
			Ok(Some(refused)) => return Err(refused),
			Err(e) if began.elapsed() < WAIT && matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)) => std::thread::sleep(SETTLE_AGAIN),
			Err(e) => return Err(fail(e)),
		}
	}
}

fn settle_file(db: &Connection, file: bool) -> rusqlite::Result<Option<String>> { // One try at the steps that read and write the file; answers why the file is refused, when it holds something other than an index of this version.
	let (version, tables): (i64, i64) = {
		let look = db.unchecked_transaction()?; // One read transaction, so the two answers are of one moment: read apart, they can fall either side of another connection's commit that makes the tables, a version of 0 beside tables already there, which is how a database that is not an index looks.
		(look.query_row("PRAGMA user_version", [], |row| row.get(0))?, look.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?) // The first read of the file, where a file that is no database at all says so.
	};
	match (version, tables) {
		(0, 0) | (FORMAT, _) => {}
		(0, _) => return Ok(Some("a database that is not an index".into())),
		(other, _) => return Ok(Some(format!("an index of version {other}, where this program keeps version {FORMAT}"))),
	}
	if file { db.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?; } // Write-ahead logging, so another process reads while this one writes; only now, on a file known to be an index or empty.
	db.execute_batch("PRAGMA synchronous = NORMAL")?; // A commit waits for the log and not for the whole file, which in write-ahead logging still leaves the database whole after a crash; the last commits before a power cut can be lost, and an update makes them again.
	if version == 0 {
		let making = Transaction::new_unchecked(db, TransactionBehavior::Immediate)?; // The write lock first, so of several that open a new file together one makes the tables and the rest find them made; left without a commit, as an error below leaves it, it rolls back.
		if making.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get::<_, i64>(0))? == 0 {
			making.execute_batch(CREATE)?;
			making.execute("INSERT INTO meta (key, value) VALUES ('tag', ?1)", [zootella_ergo::tag()])?; // This index's own name, so one drive's index can be told from another's.
			making.execute_batch(&format!("PRAGMA user_version = {FORMAT}"))?;
		}
		making.commit()?;
	}
	Ok(None)
}

fn value_of(name: &Name) -> Value { match name { Name::Text(text) => Value::Text(text.clone()), Name::Raw(raw) => Value::Blob(raw.clone()) } }
fn name_of(value: ValueRef) -> Name {
	match value { ValueRef::Text(text) => Name::Text(String::from_utf8_lossy(text).into_owned()), ValueRef::Blob(raw) => Name::Raw(raw.to_vec()), _ => Name::Text(String::new()) } // A name of any other type is no name this program wrote.
}
fn child(db: &Connection, parent: i64, name: &Name) -> rusqlite::Result<Option<i64>> { // The folder by this name in a folder, or one that stands for a folder.
	db.prepare_cached("SELECT id FROM node WHERE parent = ?1 AND name = ?2 AND kind IN (1, 9, 10, 11)")?.query_row((parent, value_of(name)), |row| row.get(0)).optional()
}
fn lookup(db: &Connection, names: &[Name]) -> rusqlite::Result<Option<i64>> { // The row for the folder these names lead down to from the root, when the index holds one.
	let mut at = ROOT;
	for name in names { match child(db, at, name)? { Some(id) => at = id, None => return Ok(None) } }
	Ok(Some(at))
}
fn ensure(db: &Connection, names: &[Name]) -> rusqlite::Result<i64> { // The same, with a row made for each folder on the way that has none, so an update that starts deep has a place to hang its rows; an update of the folders above finds those rows and keeps them.
	let mut at = ROOT;
	for name in names {
		at = match child(db, at, name)? { Some(id) => id, None => { db.execute("INSERT INTO node (parent, kind, name, fold) VALUES (?1, 1, ?2, ?3)", (at, value_of(name), fold(&name.shown())))?; db.last_insert_rowid() } };
	}
	Ok(at)
}
fn say(path: &Path) -> String { // Forward slashes, as every path fuji's JavaScript holds has.
	let text = path.to_string_lossy();
	if cfg!(windows) { text.replace('\\', "/") } else { text.into_owned() }
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Tree(PathBuf); // A folder of one test's own under the system's temporary folder, removed when the test ends, as steel's tests build theirs.
	impl Tree {
		fn new(name: &str) -> Tree { let path = std::env::temp_dir().join(format!("copper-index-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&path); std::fs::create_dir_all(&path).unwrap(); Tree(path) }
		fn file(&self, relative: &str) { let path = self.0.join(relative); std::fs::create_dir_all(path.parent().unwrap()).unwrap(); std::fs::write(path, relative).unwrap() }
		fn text(&self, relative: &str) -> String { let text = self.0.join(relative).to_string_lossy().replace('\\', "/"); text.trim_end_matches('/').to_string() } // The path as JavaScript would send it.
	}
	impl Drop for Tree { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); } }

	fn collection(name: &str) -> Tree { // Six folders, the root among them, and eleven names.
		let t = Tree::new(name);
		for f in ["notes.txt", ".hidden/Vacation.txt", "Music/vacation mix.mp3", "Photos/café.png", "Photos/Vacation 2003/IMG_1.jpg", "Photos/Vacation 2003/deep/vacation.JPG"] { t.file(f) }
		t
	}
	fn hits(t: &Tree, index: &Index, start: &str, keyword: &str) -> (u64, Vec<(String, Kind)>) { // The count, and every hit as its path below the tree and its kind, in order by path.
		let found = index.find(&t.text(start), keyword, 0, 100).unwrap();
		let mut rows: Vec<(String, Kind)> = found.hits.into_iter().map(|hit| (hit.path.strip_prefix(&format!("{}/", t.text(""))).unwrap().to_string(), hit.kind)).collect();
		rows.sort_by(|a, b| a.0.cmp(&b.0));
		(found.count, rows)
	}
	fn row(path: &str, kind: Kind) -> (String, Kind) { (path.to_string(), kind) }
	fn counts(p: &Progress) -> (u64, u64, u64, u64, bool) { (p.folders, p.names, p.added, p.removed, p.done) }

	#[test]
	fn an_update_fills_an_index_and_a_search_finds_each_name_by_itself() {
		let t = collection("fills");
		let index = Index::open("", &t.text("")).unwrap();
		assert_eq!(hits(&t, &index, "", "vacation"), (0, vec![])); // An index that holds nothing answers none.
		assert_eq!(counts(&index.update(&t.text(""), &[]).unwrap()), (6, 11, 11, 0, true));
		assert_eq!(hits(&t, &index, "", "vacation"), (4, vec![row(".hidden/Vacation.txt", Kind::File), row("Music/vacation mix.mp3", Kind::File), row("Photos/Vacation 2003", Kind::Folder), row("Photos/Vacation 2003/deep/vacation.JPG", Kind::File)])); // A folder whose name matches is one hit, a file inside it whose own name matches is another, and IMG_1.jpg between them is none; a hidden folder is searched like any other.
		assert_eq!(hits(&t, &index, "Photos", "VACATION"), (2, vec![row("Photos/Vacation 2003", Kind::Folder), row("Photos/Vacation 2003/deep/vacation.JPG", Kind::File)])); // Only beneath the start.
		assert_eq!(hits(&t, &index, "Photos/Vacation 2003", "vacation"), (1, vec![row("Photos/Vacation 2003/deep/vacation.JPG", Kind::File)])); // And the start itself is not a hit.
		assert_eq!(hits(&t, &index, "", "cafe"), (1, vec![row("Photos/café.png", Kind::File)])); // Accents folded in the name,
		assert_eq!(hits(&t, &index, "", "CAFÉ").0, 1); // and in the keyword.
		assert_eq!(hits(&t, &index, "", ".jp").0, 2); // Anywhere in a name, the extension too.
		assert_eq!(hits(&t, &index, "", "").0, 11); // Every name holds nothing.
		assert_eq!(hits(&t, &index, "nowhere", "vacation"), (0, vec![])); // A start the index has no row for.
		assert!(index.find("/somewhere/else", "a", 0, 10).is_err()); // And one that is not beneath the root.
		let some = index.find(&t.text(""), "", 3, 4).unwrap();
		assert_eq!((some.count, some.hits.len()), (11, 4)); // The count is of them all, and the hits are the ones asked for.
		let mut wrong = vec![]; // The count is the same wherever a screenful begins and however long it is: one cut short by the last name, one that ends on it exactly, one past the end, and none at all, from the root and from a folder beneath it.
		for (start, all) in [("", 11u64), ("Photos", 5)] { for offset in 0..14u32 { for limit in 0..14u32 {
			let found = index.find(&t.text(start), "", offset, limit).unwrap();
			let expected = all.saturating_sub(u64::from(offset)).min(u64::from(limit)) as usize;
			if (found.count, found.hits.len()) != (all, expected) { wrong.push(format!("{start:?} from {offset} for {limit}: counted {} with {} hits, against {all} with {expected}", found.count, found.hits.len())) }
		} } }
		assert!(wrong.is_empty(), "{}", wrong.join("\n"));
	}

	#[test]
	fn a_second_update_changes_only_what_changed_and_a_row_that_stands_keeps_its_number() {
		let t = collection("second");
		let index = Index::open("", &t.text("")).unwrap();
		index.update(&t.text(""), &[]).unwrap();
		let number = |name: &str| index.lock().query_row("SELECT id FROM node WHERE name = ?1", [name], |row| row.get::<_, i64>(0)).unwrap();
		let (mix, cafe) = (number("vacation mix.mp3"), number("café.png"));
		assert_eq!(counts(&index.update(&t.text(""), &[]).unwrap()), (6, 11, 0, 0, true)); // Nothing changed, so nothing is written.
		t.file("Music/new song.mp3");
		std::fs::remove_file(t.0.join("notes.txt")).unwrap();
		std::fs::rename(t.0.join("Photos"), t.0.join("Pictures")).unwrap();
		assert_eq!(counts(&index.update(&t.text(""), &[]).unwrap()), (6, 11, 7, 7, true)); // The new song and the six names of the renamed folder's tree are added, and notes.txt and those six removed.
		assert_eq!(hits(&t, &index, "", "vacation").1, vec![row(".hidden/Vacation.txt", Kind::File), row("Music/vacation mix.mp3", Kind::File), row("Pictures/Vacation 2003", Kind::Folder), row("Pictures/Vacation 2003/deep/vacation.JPG", Kind::File)]);
		assert_eq!(hits(&t, &index, "", "notes").0, 0);
		assert_eq!(number("vacation mix.mp3"), mix); // A row the update had no reason to touch is the same row.
		assert_ne!(number("café.png"), cafe); // And one under the renamed folder is a new one, since the update does not ask whether the two folders are one.
	}

	#[test]
	fn an_update_that_starts_deep_fills_only_beneath_its_start_and_an_update_above_keeps_what_it_made() {
		let t = collection("deep");
		let index = Index::open("", &t.text("")).unwrap();
		assert_eq!(counts(&index.update(&t.text("Photos/Vacation 2003"), &[]).unwrap()), (2, 3, 3, 0, true));
		assert_eq!(hits(&t, &index, "", "vacation").1, vec![row("Photos/Vacation 2003", Kind::Folder), row("Photos/Vacation 2003/deep/vacation.JPG", Kind::File)]); // The folders on the way down have rows, so the start is a name like any other from above.
		assert_eq!(hits(&t, &index, "", "notes").0, 0); // And nothing beside the start is known yet.
		let whole = index.update(&t.text(""), &[]).unwrap();
		assert_eq!((counts(&whole), whole.expect), ((6, 11, 6, 0, true), 4)); // The five rows the first update made stand, the rest are added, and the index knew of four folders as this update began, the root and the three on the way down.
	}

	#[test]
	fn a_path_in_skip_is_left_out_with_everything_beneath_it() {
		let t = Tree::new("skip");
		for f in ["a.txt", ".keep/index.db", ".keep/deeper/more.txt"] { t.file(f) }
		let index = Index::open("", &t.text("")).unwrap();
		assert_eq!(counts(&index.update(&t.text(""), &[t.text(".keep")]).unwrap()), (1, 1, 1, 0, true));
		assert_eq!(hits(&t, &index, "", "").1, vec![row("a.txt", Kind::File)]);
		assert_eq!(counts(&index.update(&t.text(""), &[]).unwrap()), (3, 5, 4, 0, true)); // And without the skip it is a folder like any other.
	}

	#[test]
	fn a_start_that_is_not_there_is_an_error_and_the_index_stays_as_it_was() { // A drive unplugged, or a folder deleted since: no row is removed on the word of a folder that could not be listed.
		let t = collection("missing");
		let index = Index::open("", &t.text("")).unwrap();
		index.update(&t.text(""), &[]).unwrap();
		assert!(index.update(&t.text("nowhere"), &[]).is_err());
		assert!(index.update(&t.text("notes.txt"), &[]).unwrap_err().contains("not a folder"));
		assert_eq!(hits(&t, &index, "", "").0, 11);
		assert!(!index.progress().updating); // And the next update is not refused.
	}

	#[test]
	fn a_stop_ends_the_update_and_keeps_what_it_corrected() { // The update reads stop before every name, so one already set ends the pass at the start folder, whose own row the update had made.
		let t = collection("stop");
		let index = Index::open("", &t.text("")).unwrap();
		index.stop.store(true, Relaxed);
		index.update_run(&t.text("Photos"), &[]).unwrap();
		let p = index.progress();
		assert_eq!((p.folders, p.added, p.done, p.stopped), (0, 0, false, true));
		assert_eq!(hits(&t, &index, "", "photos").1, vec![row("Photos", Kind::Folder)]);
		assert!(index.lock().is_autocommit()); // And no transaction is left open.
	}

	#[test]
	fn an_index_in_a_file_is_there_the_next_time_and_any_other_file_is_refused_and_left_alone() {
		let t = collection("file");
		let home = Tree::new("file-home");
		let database = home.text("index.db");
		let tag = |index: &Index| index.lock().query_row("SELECT value FROM meta WHERE key = 'tag'", [], |row| row.get::<_, String>(0)).unwrap();
		let first = Index::open(&database, &t.text("")).unwrap();
		first.update(&t.text(""), &[]).unwrap();
		let named = tag(&first);
		drop(first);
		let again = Index::open(&database, &t.text("")).unwrap();
		assert_eq!((hits(&t, &again, "", "vacation").0, tag(&again) == named, named.len()), (4, true, 21)); // The rows, and the index's own name.
		assert_eq!(counts(&again.update(&t.text(""), &[]).unwrap()), (6, 11, 0, 0, true));
		drop(again);

		let newer = home.text("newer.db");
		Connection::open(&newer).unwrap().execute_batch("CREATE TABLE node (id); PRAGMA user_version = 2").unwrap();
		assert!(Index::open(&newer, &t.text("")).err().unwrap().contains("version 2"));
		let other = home.text("other.db");
		Connection::open(&other).unwrap().execute_batch("CREATE TABLE recipes (name)").unwrap();
		assert!(Index::open(&other, &t.text("")).err().unwrap().contains("not an index"));
		assert_eq!(Connection::open(&other).unwrap().query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get::<_, i64>(0)).unwrap(), 1); // Nothing was added to it.
		let text = home.text("text.db");
		std::fs::write(&text, "these bytes are no database at all, and there are more than a hundred of them so that SQLite reads a whole header's worth before it says so").unwrap();
		assert!(Index::open(&text, &t.text("")).is_err());
		assert!(Index::open(&home.text("no/such/folder/index.db"), &t.text("")).is_err()); // A folder that is not there is not made.
	}

	#[test]
	fn rows_made_to_lead_around_a_loop_end_a_search_rather_than_keeping_it_going() { // A file nobody vouched for can say a folder is beneath itself; the pass down keeps each folder once and the way up stops at the root or at its ceiling. The search starts from Photos, since one from the root reads the table from end to end and goes down through nothing.
		let t = collection("loop");
		let index = Index::open("", &t.text("")).unwrap();
		index.update(&t.text(""), &[]).unwrap();
		index.lock().execute_batch("UPDATE node SET parent = (SELECT id FROM node WHERE name = 'deep') WHERE id = 1").unwrap(); // The root beneath its own great-grandchild, so going down from Photos comes around to Photos again.
		let found = index.find(&t.text("Photos"), "vacation", 0, 100).unwrap();
		assert_eq!((found.count, found.hits.len()), (4, 4)); // Every name on the loop, each once.
		index.lock().execute_batch("UPDATE node SET parent = id WHERE name = 'Music'").unwrap(); // And a folder that is its own parent, which nothing now leads down to.
		assert_eq!(index.find(&t.text("Photos"), "vacation", 0, 100).unwrap().count, 3);
	}

	#[test]
	fn a_new_index_opened_by_several_at_once_opens_for_every_one() { // A search and an update can both be the first to name a new database, and so can two processes; each opens it with a connection of its own in the same moment, one makes the tables, and the rest must wait their turn and find them made.
		let home = Tree::new("open-at-once");
		let mut wrong = vec![]; // Every open that failed, so one run shows them all.
		for round in 0..8 { // A few rounds, since before open took turns nearly every round failed, and each round waits on real locks.
			let database = home.text(&format!("{round}.db"));
			let together = std::sync::Arc::new(std::sync::Barrier::new(4));
			let opens: Vec<_> = (0..4).map(|_| { let (database, together) = (database.clone(), together.clone()); std::thread::spawn(move || { together.wait(); Index::open(&database, "/") }) }).collect();
			let opened: Vec<_> = opens.into_iter().map(|open| open.join().unwrap()).collect(); // All held open until every one has answered.
			for open in &opened { if let Err(e) = open { wrong.push(format!("round {round}: {e}")) } }
			if let Some(Ok(index)) = opened.first() { let rows = index.lock().query_row("SELECT count(*) FROM node", [], |row| row.get::<_, i64>(0)).unwrap(); if rows != 1 { wrong.push(format!("round {round}: {rows} rows where the root's one belongs")) } }
		}
		assert!(wrong.is_empty(), "{}", wrong.join("\n"));
	}

	/*
	The tests of locks below ask whether SQLite's locks hold between two processes on the drive that holds INDEX_LOCK_FOLDER, or on the system's temporary folder when that is not set, which is the question a drive's file system and the platform's driver for it answer together: SQLite takes turns through the operating system's file locks, and in write-ahead logging mode through memory two processes share by way of a file. Each starts this test binary again as its second process, running the test beneath them as that process's whole job. Run them by name on each platform against a folder on each kind of drive an index may sit on, an exFAT one above all:

		INDEX_LOCK_FOLDER=/Volumes/Stick/some-folder cargo test -p copper locks -- --ignored

	Each makes one small file in the folder and removes it. A process killed is not a drive pulled or the power cut, which neither tries.
	*/
	fn lock_folder() -> String { std::env::var("INDEX_LOCK_FOLDER").unwrap_or_else(|_| std::env::temp_dir().to_string_lossy().into_owned()) }
	fn lock_remove(database: &str) { for end in ["", "-wal", "-shm"] { let _ = std::fs::remove_file(format!("{database}{end}")); } }
	fn lock_second(database: &str, role: &str) -> std::process::Child { // This test binary started again as the second process, with what to do in its environment.
		std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "index::tests::the_second_process", "--ignored", "--nocapture"]).env("INDEX_LOCK_DATABASE", database).env("INDEX_LOCK_ROLE", role).stdout(std::process::Stdio::piped()).spawn().unwrap()
	}
	const LOCK_ROWS: i64 = 2000;

	#[test]
	#[ignore = "the second process of the tests of locks, which start it themselves"]
	fn the_second_process() {
		let (Ok(database), Ok(role)) = (std::env::var("INDEX_LOCK_DATABASE"), std::env::var("INDEX_LOCK_ROLE")) else { return };
		let index = Index::open(&database, "/").unwrap();
		let db = index.lock();
		if role == "hold" { // Take the write lock, say so, and keep it until the first process closes the pipe.
			db.execute_batch("BEGIN IMMEDIATE; INSERT INTO node (parent, kind, name, fold) VALUES (1, 0, 'held', 'held')").unwrap();
			println!("holding");
			let _ = std::io::Read::read(&mut std::io::stdin(), &mut [0u8; 1]);
			db.execute_batch("ROLLBACK").unwrap();
		} else { // Write rows a few at a time, each few a transaction.
			for n in 0..LOCK_ROWS / 10 { db.execute_batch("BEGIN IMMEDIATE").unwrap(); for _ in 0..10 { db.execute("INSERT INTO node (parent, kind, name, fold) VALUES (1, 0, ?1, ?1)", [format!("{role}-{n}")]).unwrap(); } db.execute_batch("COMMIT").unwrap(); }
		}
	}

	#[test]
	#[ignore = "starts a second process and writes a file in INDEX_LOCK_FOLDER; run by name, on each kind of drive"]
	fn locks_turn_a_second_writer_away_while_another_process_writes_and_let_a_reader_in() {
		let database = format!("{}/copper-index-lock-held-{}.db", lock_folder(), std::process::id());
		lock_remove(&database);
		let index = Index::open(&database, "/").unwrap();
		let mut second = std::process::Command::new(std::env::current_exe().unwrap()).args(["--exact", "index::tests::the_second_process", "--ignored", "--nocapture"]).env("INDEX_LOCK_DATABASE", &database).env("INDEX_LOCK_ROLE", "hold").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
		let mut said = std::io::BufReader::new(second.stdout.take().unwrap());
		let mut line = String::new();
		while !line.contains("holding") { line.clear(); assert!(std::io::BufRead::read_line(&mut said, &mut line).unwrap() > 0, "the second process ended before it held the lock") }
		let during = {
			let db = index.lock();
			db.busy_timeout(Duration::ZERO).unwrap(); // Ask once and do not wait, so the answer is the lock's.
			(db.execute_batch("BEGIN IMMEDIATE").map_err(|e| e.to_string()), db.query_row("SELECT count(*) FROM node", [], |row| row.get::<_, i64>(0)).map_err(|e| e.to_string()))
		};
		drop(second.stdin.take()); // The second process lets go.
		second.wait().unwrap();
		let after = index.lock().execute_batch("BEGIN IMMEDIATE; ROLLBACK").map_err(|e| e.to_string());
		drop(index);
		lock_remove(&database);
		assert_eq!((during.0.unwrap_err().contains("locked"), during.1, after), (true, Ok(1), Ok(())), "turned away while the other writes, still reading, seeing none of its unfinished rows, and let in once it lets go");
	}

	#[test]
	#[ignore = "starts two more processes and writes a file in INDEX_LOCK_FOLDER; run by name, on each kind of drive"]
	fn locks_keep_every_row_of_two_processes_writing_at_once_and_a_reader_sees_only_whole_transactions() {
		let database = format!("{}/copper-index-lock-two-{}.db", lock_folder(), std::process::id());
		lock_remove(&database);
		let index = Index::open(&database, "/").unwrap();
		let mut writers = [lock_second(&database, "a"), lock_second(&database, "b")];
		let (mut reads, mut ragged) = (0, 0);
		while writers.iter_mut().any(|writer| writer.try_wait().unwrap().is_none()) {
			let rows = index.lock().query_row("SELECT count(*) FROM node", [], |row| row.get::<_, i64>(0)).unwrap();
			reads += 1;
			if (rows - 1) % 10 != 0 { ragged += 1 }
		}
		let (rows, whole) = { let db = index.lock(); (db.query_row("SELECT count(*) FROM node", [], |row| row.get::<_, i64>(0)).unwrap(), db.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0)).unwrap()) };
		drop(index);
		lock_remove(&database);
		assert_eq!((rows, ragged, whole.as_str()), (1 + 2 * LOCK_ROWS, 0, "ok"), "after {reads} reads beside the two writers");
	}
}
