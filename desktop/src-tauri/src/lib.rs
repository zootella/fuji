//brass's root: the handler list, which is the whole of what the page may ask of the machine; the state commands share; the window events; and setup. Where code lives in fuji, and why the commands are shaped as they are, is architecture.md at the repository root

mod desktop;//compile desktop.rs as a module named desktop: text the page hands down to be written on the way out
mod dialog;//and dialog.rs: the system's boxes for opening files, choosing a folder, and saving a file, put up for the page, or on the Mac for the menu bar with no window
mod disk;//and disk.rs: file commands, one line each over steel's disk, and the contract they keep
mod find;//and find.rs: the command over steel's find, many folders read in one call, and why
mod icon;//and icon.rs: the two commands over copper's icons, the system's icon for one kind of file at a time, and where windows keeps it
mod inventory;//and inventory.rs: the inventory's commands, which start copper's loop over a folder's whole tree, read its counts and stop it
mod index;//and index.rs: the index's commands, which update copper's index of the names beneath a folder, and search it
mod launch;//and launch.rs: the two commands over copper's launch services
mod locale;//and locale.rs: the command over copper's locale, how the user's system writes numbers
#[cfg(target_os = "macos")]//the dock menu is a macos idea and the module is all AppKit
mod dock;//and dock.rs: the dock icon's own menu, and its one New Window item
mod log;//and log.rs: the log's text, held from both sides and written on the way out
mod memory;//and memory.rs: the command over copper's memory report, with the engine's process ids from this window's webview; how much memory the machine has and is using, and what this process and its web engine's processes take
#[cfg(target_os = "macos")]//the whole module is macos-only: it calls tauri menu methods that do not exist on other targets, and a menu belongs along the top of the screen only here
mod menu;//and menu.rs: the menu bar
#[cfg(not(target_os = "macos"))]
mod menu {//off the mac there is no menu bar, so the commands the page has for it answer at once and change nothing: the page calls them on every platform, and this is the degenerate case
	#[tauri::command]
	pub fn menu_text(_id: String, _text: String) -> Result<(), String> { Ok(()) }
	#[tauri::command]
	pub fn menu_waiting() -> String { String::new() }
	#[tauri::command]
	pub fn menu_enable(_menu: String, _item: String, _enabled: bool) -> Result<(), String> { Ok(()) }
	#[tauri::command]
	pub fn menu_answer(_items: Vec<String>) {}
	pub fn menu_focused(_label: &str) {}//and the two the window events below call, which with no menu bar have no order to keep
	pub fn menu_closed(_label: &str) {}
}
mod media;//and media.rs: the media library, libmpv, which plays sound and video and answers what a media file is
mod open;//and open.rs: the files the operating system handed over, held for the window made to show them
mod panel;//and panel.rs: the command over copper's panel
mod paths;//and paths.rs: where this copy of the program is
mod process;//and process.rs: other programs, handed a file or an address the way a double-click would
mod registry;//and registry.rs: the five commands over copper's registry
mod scout;//and scout.rs: the command for the scout, fuji's own reader of a file's first bytes in steel, the safe crate in rust/steel, which says what the bytes are and what the common formats keep in their header
mod thumbnail;//and thumbnail.rs: the two commands over copper's thumbnailer, one path at a time
mod touch;//and touch.rs: trackpad scrolls dropped before the page sees them, for the windows that asked
mod uptime;//and uptime.rs: the command over copper's uptime, since the operating system started the process and since main began
mod window;//and window.rs: making windows, placing them, and how long the process outlives them

//the body of a command that waits, run on tokio's blocking pool inside an autorelease pool, and answered as a value however it ends: what the body returned, or an error if it panicked. The essay above disk_readdir in disk.rs says why every waiting command goes through here, and what it costs, and the one below why every body gets a pool
pub(crate) async fn run_blocking<T: Send + 'static>(body: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
	tauri::async_runtime::spawn_blocking(move || pooled(body)).await.map_err(|e| format!("the command panicked: {e}"))?
}

/*
Every body run_blocking runs gets an autorelease pool of its own on the Mac, drained as the body ends.

Apple's frameworks hand some objects back autoreleased, freed when the thread's autorelease pool next drains rather than when the caller is done with them. AppKit drains one on the main thread after every event, and NSOperationQueue and GCD drain one after every piece of work, so code there never thinks about it. A thread on Tokio's blocking pool has none: Apple never saw it made, so whatever is autoreleased on it waits until the thread exits, and a thread kept busy by a burst of work does not exit. Apple's two guides say what to do, and it is this. Advanced Memory Management: if you detach a thread, you need to create your own autorelease pool block, and a long-lived thread that may autorelease a lot should use them, otherwise autoreleased objects accumulate and your memory footprint grows. Threading Programming Guide: long-lived threads should create additional autorelease pools to free objects more frequently.

It is here, around every body, rather than in each body that calls Apple, because the need belongs to the thread rather than to the call, and because a body that needed one and lacked it was the mistake: panel.rs asked CoreGraphics without one. The obvious callers are AppKit and Foundation, in launch.rs, but ImageIO and CoreGraphics are C interfaces that link Foundation and the Objective-C runtime all the same, so nothing that calls into Apple can be sure it autoreleases nothing. A body that never does, like std::fs in disk.rs, gets a pool that stays empty, which costs a push and a pop against a disk read. objc2's pool pops itself when a panic unwinds through it, so a panicking body still comes back to the page as an error.

Windows and Linux run the body as it is. COM on Windows, which the thumbnail initializes and uninitializes around each render, was weighed for this same level, once per thread, and stays where it is; the comment above Com in thumbnail.rs says why.
*/
#[cfg(target_os = "macos")]
fn pooled<T>(body: impl FnOnce() -> T) -> T { objc2::rc::autoreleasepool(|_| body()) }
#[cfg(not(target_os = "macos"))]
fn pooled<T>(body: impl FnOnce() -> T) -> T { body() }

pub fn run() {
	match std::env::args_os().nth(1).and_then(|argument| argument.into_string().ok()).as_deref() {//an inventory with no window, in the sandbox process an inventory started or from the command line: copper's from here, before the panic hook, the launch moment and Tauri, so it makes no window and never counts as a launch
		Some(copper::inventory::SANDBOX_SWITCH) => copper::inventory::sandbox_serve(),
		Some(copper::inventory::COMMAND_SWITCH) => copper::inventory::command_serve(),
		Some(copper::sandbox::CHECK_SWITCH) => copper::sandbox::check_serve(),
		_ => {}
	}
	log::log_panics();//before anything can panic, so every panic after this has its place in the log; a line held for the log survives a panic run_blocking catches, and is lost with the rest of the held text in one that ends the process
	window::window_launch();//first of all, so this copy's launch moment is when it started; window.rs tells a flurry of copies from a deliberate second launch by it
	tauri::Builder::default()//start building the Tauri application
		.plugin(tauri_plugin_dialog::init())//for its Rust half, which dialog.rs calls to put up the system's open and save boxes off the Mac, where AppKit's are called directly; capabilities grant the page none of it
		.manage(desktop::ExitFiles::default())//shared state any command can reach: text handed down to be written on the way out
		.manage(open::OpenFiles::default())//and the paths the operating system handed fuji, waiting for the page to be built and ask for them
		.manage(media::Players::default())//and the media library's players, one per window, for the window that closes mid-play to be rid of
		.manage(inventory::Inventories::default())//and the inventories under way, so the page can ask how one is going and tell it to stop
		.manage(index::Indexes::default())//and the indexes open, each with the update over it, so the page can ask how one is going and tell it to stop
		.invoke_handler(//the complete list of what javascript may invoke; a name absent here cannot be called at all
			tauri::generate_handler![
				disk::disk_readdir, //functions we've written in disk.rs
				disk::disk_peek,
				disk::disk_stat,
				disk::disk_statvfs,
				disk::disk_volume,
				disk::disk_read,
				disk::disk_write,
				disk::disk_append,
				disk::disk_copy,
				disk::disk_rename,
				disk::disk_mkdir,
				disk::disk_rmdir,
				disk::disk_unlink,
				disk::disk_erase,
				disk::disk_move,
				disk::disk_trash,
				disk::disk_hide,
				find::find_folders,//and in find.rs
				desktop::desktop_exit_hold,//and in desktop.rs
				dialog::dialog_open,//and in dialog.rs
				dialog::dialog_save,
				log::log_start,//and in log.rs
				log::log_append,
				launch::launch_opens,//and in launch.rs
				launch::launch_set,
				locale::locale_grouping,//and in locale.rs
				memory::memory_report,//and in memory.rs
				media::media_version,//and in media.rs
				media::media_start,
				media::media_send,
				media::media_read,
				media::media_stop,
				media::media_probe,
				media::media_frame,
				panel::panel_resolution,//and in panel.rs
				thumbnail::thumbnail_render,//and in thumbnail.rs
				thumbnail::thumbnail_natural,
				icon::icon_render,//and in icon.rs
				icon::icon_location,
				open::open_files,//and in open.rs
				paths::paths_executable,//and in paths.rs
				process::process_open,//and in process.rs
				registry::registry_get,//and in registry.rs
				registry::registry_set,
				registry::registry_delete,
				registry::registry_notify,
				registry::registry_opens,
				scout::scout_tip,//and in scout.rs
				inventory::inventory_take,//and in inventory.rs
				inventory::inventory_progress,
				inventory::inventory_stop,
				index::index_update,//and in index.rs
				index::index_progress,
				index::index_stop,
				index::index_find,
				index::index_close,
				touch::touch_block,//and in touch.rs
				uptime::uptime_process,//and in uptime.rs
				menu::menu_text,//and in menu.rs, or its stand-in off the mac
				menu::menu_waiting,
				menu::menu_enable,
				menu::menu_answer,
				window::window_engine,//and in window.rs
				window::window_new,
				window::window_note,
				window::window_quit,
				window::window_title_hide,
				window::window_constraint_lift,
				window::window_drag,
				window::window_frame,
				window::window_frame_set,
				window::window_fullscreen_enter,
				window::window_fullscreen_leave,
				window::window_video_make,
				window::window_video_place,
				window::window_video_drop,
			]
		)
		.on_window_event(|window, event| {//a window on its way out takes its player with it and stops its inventories and its updates, and its video view goes with its window; asked to close is the moment, while the window still stands, and destroyed is the backstop for a window that went without asking. The view goes first: on linux that frees the player's render context while the area can still be drawn to, so the destroy on the pool after finds nothing left to free
			if matches!(event, tauri::WindowEvent::CloseRequested { .. } | tauri::WindowEvent::Destroyed) { window::window_video_closed(window.label()); media::media_window_closed(tauri::Manager::app_handle(window), window.label()); inventory::inventory_window_closed(tauri::Manager::app_handle(window), window.label()); index::index_window_closed(tauri::Manager::app_handle(window), window.label()); menu::menu_closed(window.label()); window::window_fullscreen_closed(window.label()); window::window_constraint_closed(window.label()) }//and the menu bar forgets the window, which answers nothing from here, and so does fuji's fullscreen, which the window cannot be in once it has gone
			if matches!(event, tauri::WindowEvent::Focused(true)) { menu::menu_focused(window.label()) }//the order the menu bar looks through for a window that answers an item the one in front does not
		})
		.setup(|_app| {//before any page exists, which is the whole reason this is here rather than in the page; the underscore is for windows and linux, where both lines that read it are compiled away
			#[cfg(target_os = "macos")]
			menu::menu_set(_app.handle())?;//the mac alone has a menu bar along the top of the screen; everywhere else this would put a menu inside the window, so menu.rs is gated here rather than in itself
			#[cfg(target_os = "macos")]
			dock::dock_install(_app.handle());//and the other menu, the one on the dock icon
			#[cfg(target_os = "linux")]
			copper::media::locale();//after GTK, which the runtime started before this and which set the process's locale from the environment, and before any player is made; media.rs says what the library asks
			touch::touch_start();//watch scroll wheel events for the pages that will ask to be spared a trackpad's; every platform calls it and only the mac installs anything
			Ok(())
		})
		.build(tauri::generate_context!())//build and then run with a closure, rather than a bare run that never returns, so the closure below sees every event the loop produces; Exit among them is the last chance to write to disk, and desktop.rs has why
		.expect("error while building tauri application")//panic if startup fails (e.g. bad config)
		.run(|app, event| {//this closure sees every event the application loop produces, for the life of the process
			match event {
				tauri::RunEvent::Ready => window::window_first(app, open::open_argv()),//fuji's first window, unless a picture has already been given one; window.rs has why that is a whole rule rather than a launch case
				tauri::RunEvent::Exit => { desktop::desktop_exit_write(app); log::log_write() }//the one event every quit path reaches; desktop.rs says why
				tauri::RunEvent::ExitRequested { code, api, .. } => {//raised only when the last window is destroyed, and never by the mac quit menu or a logout, which reach Exit above instead
					desktop::desktop_exit_write(app); log::log_write();//write now, rather than at a quit that on the mac may be hours away or may never come before the machine is turned off
					if code.is_none() && window::window_stays_resident() { api.prevent_exit() }//a code means somebody asked to exit on purpose; without one this is the last window closing, and the mac alone keeps the process and its dock icon after that
				}
				#[cfg(target_os = "macos")]//the variant is gated to macos, ios and android in tauri itself, so an arm without this would not compile on windows
				tauri::RunEvent::Opened { urls } => window::window_open(app, open::open_urls(urls)),//the user opened pictures with fuji; at launch this is what fuji started for and arrives before the arm above, and afterwards it is a request for another window. Either way the pictures get a window of their own
				#[cfg(target_os = "macos")]
				tauri::RunEvent::Reopen { has_visible_windows, .. } => { if !has_visible_windows { window::window_open(app, vec![]) } }//the dock icon clicked with nothing behind it, which is how a mac user asks a resident application for a window back
				#[cfg(target_os = "macos")]//this variant exists on every desktop, unlike the two above; what is mac-only is fuji's menu module, which nothing off the mac compiles
				tauri::RunEvent::MenuEvent(event) => menu::menu_chosen(app, event),//fuji makes a window itself and hands the other five items to the page, which already knows how to do them
				_ => {}//RunEvent is non-exhaustive, and everything else is somebody else's business
			}
		});
}
