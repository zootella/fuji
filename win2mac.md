# Windows to Mac

The video window's layout was built on the Windows 10 box and seen only there. Open a video window with `v` from the contact sheet. The buttons in its toolbar give the placeholder screen each shape, and a diamond in the screen touches the middles of its four edges, so an edge in the wrong place shows as a point cut off or standing clear.

**The layout in WKWebView.** `VideoWindow.vue` sizes the screen with container query units and an `aspect-ratio` whose terms are CSS variables, and keeps the toolbar from taking room with a flex item that has no least size; the essay above `.myPage` says how. Look at each shape in a window, resized wide and narrow: the screen is as large as the room inside the margin allows, the toolbar is beneath it for a shape as wide as it is tall or wider and to its right for an upright one, and no content of the toolbar's makes the screen smaller. The wrong answer is a screen that floats short of the room while the toolbar has width or height to spare.

**The green button's fullscreen.** `fills` in `VideoWindow.vue` learns of fuji's own fullscreen from `fullscreenOurs` and of a maximized window from Tauri's `isMaximized`, and knows nothing of a macOS Space. So a window sent to a Space by the green button likely keeps the margin and the band of a window among others. See whether it does, and whether the page should run to the screen's edges there as it does in fuji's own fullscreen.

**A zoomed window.** Windows maximizes where the Mac zooms, and the page drops its margin on the left, right and bottom whenever `isMaximized` answers yes. See what a zoomed video window looks like: whether the Mac reports it as maximized at all, and whether a screen that runs to the window's side edges under the band reads right beneath the real traffic lights.

**Fuji's fullscreen, entered from a window and from a zoomed window.** In fuji's fullscreen the page has no margin and no band. On the MacBook, see where the diamond's top point falls against the notch. And enter fullscreen from a zoomed window as well as a plain one, since Windows has a fault on that path, which the next item is about, and the Mac may or may not have a counterpart.

**Move fuji to the current Tauri, which the Mac leads.** On Windows 10, a video window that is maximized and then double-clicked into fullscreen shows strips along the top and bottom that the page does not paint, holding stale pixels; from a window that is not maximized it does not happen, and the contact sheet's window, which keeps its title bar, never shows it. The cause is in tao 0.35.3, which the lockfile holds beneath tauri 2.11.5: answering `WM_NCCALCSIZE` in `event_loop.rs`, it gives a maximized window without decorations the monitor's work area for its inside, and never asks whether the window is in fullscreen. tao's changelog lists the fix under 0.37.2, "fix a gap at the bottom of an undecorated window that goes fullscreen while maximized". tauri 2.13.0, with tauri-runtime-wry 2.13.0, asks for tao 0.38 and wry 0.58.2, so the upgrade carries it. Things the upgrade moves that fuji leans on:

- wry goes from 0.55 to 0.58, and the native rectangles a video draws in, in `window.rs`, each lean on how wry arranges its views.
- `desktop/src-tauri/Cargo.toml` holds `webview2-com` and a `windows-core` at the versions its comments say Tauri brings, which a newer Tauri may bring at others.
- `@tauri-apps/api` and `@tauri-apps/cli` move with the crates.

The Windows box then looks for the strips again, maximized to fullscreen and back, since the changelog speaks of a gap at the bottom and the strips seen were top and bottom. No workaround was written into the video window for it.
