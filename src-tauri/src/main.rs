// Nightreign Companion: desktop shell.
// Shows the planner page and gives it read-only access to Nightreign save files:
// list them, read one, let the user pick one, and say when the game rewrites it.
// Settings > Updates checks GitHub for a newer release; the installed app downloads, checks the signature of and
// installs it (Tauri's updater), the portable one opens the release page.
// Also runs the overlay: a small click-through window on top of the game that shows this run's Nightlord
// (read from the save by the planner page) and a timer started by a global hotkey. It never touches the game itself.
// A tray icon opens the planner, shows or hides the overlay and quits; Settings > App can make the close and minimize
// buttons hide the planner there instead, so the overlay keeps working with the window out of the way.
// If WebView2 itself dies under it (tools that hook into other programs' drawing, like RivaTuner's on-screen display,
// can crash it on Alt+Tab), the app starts again on its own: shown if you were in it, otherwise quietly in the tray.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, UNIX_EPOCH},
};
use tauri::{
    ipc::Response,
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use tauri_plugin_updater::UpdaterExt;
use tauri_plugin_window_state::StateFlags;

#[derive(Serialize, Clone)]
struct SaveInfo {
    path: String,
    file: String,
    folder: String,
    kind: String,
    mtime: f64,
    size: u64,
}

#[derive(Serialize)]
struct SaveList {
    root: String,
    saves: Vec<SaveInfo>,
}

#[derive(Default)]
struct AppState {
    picked: Mutex<Vec<PathBuf>>,
    watch_gen: AtomicU64,
    /// the overlay's hotkeys: the Dreglord timer's, the day timer's and the one that shows or hides the overlay ("" = off)
    hk_timer: Mutex<String>,
    hk_toggle: Mutex<String>,
    hk_day: Mutex<String>,
    toggle_sc: Mutex<Option<Shortcut>>,
    day_sc: Mutex<Option<Shortcut>>,
    hk_stop: Mutex<String>,
    stop_sc: Mutex<Option<Shortcut>>,
    /// the map overlay's show/hide key ("" = off)
    hk_map: Mutex<String>,
    map_sc: Mutex<Option<Shortcut>>,
    /// Settings > App: the close button, or minimizing, hides the planner in the tray instead
    close_to_tray: AtomicBool,
    /// the overlay is unlocked, being dragged to a new place
    ov_moving: AtomicBool,
    /// the connection to the Discord app on this computer, for the status line; None until there is something to show
    discord: Mutex<Option<discord_rich_presence::DiscordIpcClient>>,
    min_to_tray: AtomicBool,
    /// whether the planner window has the focus, so a restart after a crash knows whether to come to the front
    main_focused: AtomicBool,
    /// Settings > Backups: the save to copy when the app closes or from the tray, and how many copies to keep
    backup: Mutex<BackupCfg>,
    /// Settings > OBS: on, what the page shows (the planner's JSON) and its version, and whether the little
    /// web server for it is up
    obs: Mutex<ObsState>,
    obs_up: AtomicBool,
}

#[derive(Default)]
struct ObsState {
    on: bool,
    ver: u64,
    json: String,
}

#[derive(Default, Clone)]
struct BackupCfg {
    path: String,
    label: String,
    on_close: bool,
    max: u32,
    tz_min: i64,
    /// how many copies made by hand (the button, the tray) to keep, apart from the rest (0 = all)
    max_manual: u32,
}

/// %APPDATA%\Nightreign
fn save_root() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap_or_default();
        PathBuf::from(home).join("AppData").join("Roaming")
    });
    base.join("Nightreign")
}

fn has_save_ext(p: &Path) -> bool {
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("sl2") | Some("co2") | Some("db2"))
}

/// NR0000.sl2 (normal game), NR0000.co2 (Seamless Co-op / alt saves) and NR0000.db2 (the Daybreak mod); never .bak or other files.
fn is_save_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let (stem, ext) = match lower.rsplit_once('.') {
        Some(x) => x,
        None => return false,
    };
    (ext == "sl2" || ext == "co2" || ext == "db2") && stem.len() == 6 && stem.starts_with("nr") && stem[2..].chars().all(|c| c.is_ascii_digit())
}

fn mtime_ms(meta: &fs::Metadata) -> f64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

fn describe(p: &Path) -> Option<SaveInfo> {
    let meta = fs::metadata(p).ok()?;
    if !meta.is_file() {
        return None;
    }
    let file = p.file_name()?.to_string_lossy().to_string();
    let folder = p.parent().and_then(|d| d.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let lf = file.to_ascii_lowercase();
    let kind = if lf.ends_with(".co2") { "seamless" } else if lf.ends_with(".db2") { "daybreak" } else { "normal" };
    Some(SaveInfo { path: p.to_string_lossy().to_string(), file, folder, kind: kind.into(), mtime: mtime_ms(&meta), size: meta.len() })
}

/// Only saves under %APPDATA%\Nightreign, or files the user picked in the dialog, can be read.
fn readable(p: &Path, state: &AppState) -> bool {
    if !has_save_ext(p) {
        return false;
    }
    if let (Ok(full), Ok(root)) = (fs::canonicalize(p), fs::canonicalize(save_root())) {
        if full.starts_with(&root) {
            return true;
        }
    }
    state.picked.lock().map(|v| v.iter().any(|x| x == p)).unwrap_or(false)
}

fn picked_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("picked-saves.json"))
}

#[tauri::command]
fn list_saves(state: State<AppState>) -> SaveList {
    let root = save_root();
    let mut saves: Vec<SaveInfo> = Vec::new();
    if let Ok(dirs) = fs::read_dir(&root) {
        for d in dirs.flatten() {
            if !d.path().is_dir() {
                continue;
            }
            if let Ok(files) = fs::read_dir(d.path()) {
                for f in files.flatten() {
                    if is_save_name(&f.file_name().to_string_lossy()) {
                        if let Some(info) = describe(&f.path()) {
                            saves.push(info);
                        }
                    }
                }
            }
        }
    }
    if let Ok(picked) = state.picked.lock() {
        for p in picked.iter() {
            let s = p.to_string_lossy().to_string();
            if !saves.iter().any(|x| x.path == s) {
                if let Some(info) = describe(p) {
                    saves.push(info);
                }
            }
        }
    }
    saves.sort_by(|a, b| b.mtime.partial_cmp(&a.mtime).unwrap_or(std::cmp::Ordering::Equal));
    SaveList { root: root.to_string_lossy().to_string(), saves }
}

#[tauri::command]
fn read_save(path: String, state: State<AppState>) -> Result<Response, String> {
    let p = PathBuf::from(&path);
    if !readable(&p, &state) {
        return Err("Not allowed".into());
    }
    fs::read(&p).map(Response::new).map_err(|e| e.to_string())
}

#[tauri::command]
async fn pick_save(app: AppHandle, state: State<'_, AppState>) -> Result<Option<SaveInfo>, String> {
    let mut dlg = app.dialog().file().set_title("Pick a Nightreign save").add_filter("Nightreign save", &["sl2", "co2", "db2"]);
    let root = save_root();
    if root.is_dir() {
        dlg = dlg.set_directory(root);
    }
    let Some(chosen) = dlg.blocking_pick_file() else { return Ok(None) };
    let p = chosen.into_path().map_err(|e| e.to_string())?;
    if !has_save_ext(&p) {
        return Err("Pick a .sl2, .co2 or .db2 save".into());
    }
    if let Ok(mut picked) = state.picked.lock() {
        if !picked.contains(&p) {
            picked.push(p.clone());
        }
        if let Some(file) = picked_file(&app) {
            let _ = fs::create_dir_all(file.parent().unwrap_or(Path::new(".")));
            let list: Vec<String> = picked.iter().map(|x| x.to_string_lossy().to_string()).collect();
            let _ = fs::write(file, serde_json::to_string(&list).unwrap_or_default());
        }
    }
    Ok(describe(&p))
}

/// Polls the save every 2 s; when the game rewrites it, waits for the writes to settle and tells the page.
#[tauri::command]
fn watch_save(path: String, app: AppHandle, state: State<AppState>) -> bool {
    let p = PathBuf::from(&path);
    if !readable(&p, &state) {
        return false;
    }
    let gen = state.watch_gen.fetch_add(1, Ordering::SeqCst) + 1;
    thread::spawn(move || {
        let stamp = |p: &Path| fs::metadata(p).map(|m| (mtime_ms(&m), m.len())).unwrap_or((0.0, 0));
        let mut last = stamp(&p);
        loop {
            thread::sleep(Duration::from_secs(2));
            if app.state::<AppState>().watch_gen.load(Ordering::SeqCst) != gen {
                return; // a newer watch replaced this one
            }
            let now = stamp(&p);
            if now != last {
                thread::sleep(Duration::from_millis(1500));
                last = stamp(&p);
                let _ = app.emit("saves:changed", path.clone());
            }
        }
    });
    true
}

const OVERLAY_W: f64 = 240.0;

#[derive(Serialize)]
struct OverlayPos {
    x: f64,
    y: f64,
    /// the same place in the screen's own pixels: what the overlay goes back to, whatever the screens' scaling
    px: i32,
    py: i32,
}

/// Opens the overlay window (or shows it again where it was): borderless, transparent, always on top, clicks pass through.
/// It goes to px, py (screen pixels) when the page has them, else to x, y (logical pixels, from before 0.93.8).
/// Async because creating a window from a synchronous command can deadlock on Windows.
#[tauri::command]
async fn overlay_show(app: AppHandle, x: Option<f64>, y: Option<f64>, px: Option<i32>, py: Option<i32>) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("overlay") {
        // once made, the window stays up and showing or hiding only changes what it draws: on Windows every later show()
        // of a window makes it the active one, which takes the keyboard and mouse from the game for a moment
        let _ = app.emit("overlay:vis", true);
        if !w.is_visible().unwrap_or(true) {
            w.show().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let mut b = WebviewWindowBuilder::new(&app, "overlay", WebviewUrl::App("overlay.html".into()))
        .title("Nightreign overlay")
        .inner_size(OVERLAY_W, 112.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false);
    b = match (x, y) {
        (Some(x), Some(y)) => b.position(x, y),
        _ => b.position(40.0, 40.0),
    };
    let w = b.build().map_err(|e| e.to_string())?;
    watch_crashes(&w);
    w.set_ignore_cursor_events(true).map_err(|e| e.to_string())?;
    if let (Some(px), Some(py)) = (px, py) {
        place_overlay(&w, px, py);
        // right after Windows starts, a screen can show up a few seconds late and Windows moves the window off it:
        // for a while, put it back where it belongs, unless it is being moved by hand
        let w2 = w.clone();
        std::thread::spawn(move || {
            for _ in 0..20 {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                if w2.state::<AppState>().ov_moving.load(Ordering::SeqCst) {
                    return;
                }
                match w2.outer_position() {
                    Ok(p) if (p.x, p.y) != (px, py) => place_overlay(&w2, px, py),
                    Ok(_) => {}
                    Err(_) => return,
                }
            }
        });
    }
    Ok(())
}

/// Puts the overlay's top left corner at px, py in screen pixels; if Windows reports it a few pixels off (the window's
/// invisible frame), corrects once for the difference.
fn place_overlay(w: &tauri::WebviewWindow, px: i32, py: i32) {
    let _ = w.set_position(tauri::PhysicalPosition::new(px, py));
    if let Ok(p) = w.outer_position() {
        let (dx, dy) = (p.x - px, p.y - py);
        if (dx, dy) != (0, 0) && dx.abs() < 40 && dy.abs() < 40 {
            let _ = w.set_position(tauri::PhysicalPosition::new(px - dx, py - dy));
        }
    }
}

#[tauri::command]
async fn overlay_hide(app: AppHandle) -> Result<(), String> {
    // hide, not close: shown again, it comes back exactly where it was (and locked, if it was hidden mid-move: the page
    // pins its blocks where they are and shrinks back to them)
    let was_moving = app.state::<AppState>().ov_moving.swap(false, Ordering::SeqCst);
    match app.get_webview_window("overlay") {
        Some(w) => {
            let _ = w.set_ignore_cursor_events(true);
            if was_moving {
                let _ = app.emit("overlay:locked", true);
            }
            // hidden by drawing nothing, not by hiding the window (see overlay_show)
            app.emit("overlay:vis", false).map_err(|e| e.to_string())
        }
        None => Ok(()),
    }
}

/// Unlocked, the overlay takes the mouse so it can be dragged; locked, clicks go through to the game.
/// Returns where it sits now, in logical pixels, so the page can remember it.
#[tauri::command]
async fn overlay_lock(app: AppHandle, locked: bool) -> Result<Option<OverlayPos>, String> {
    let Some(w) = app.get_webview_window("overlay") else { return Ok(None) };
    w.set_ignore_cursor_events(locked).map_err(|e| e.to_string())?;
    app.state::<AppState>().ov_moving.store(!locked, Ordering::SeqCst);
    // while you move its blocks the overlay covers its whole screen, over everything (the planner too), and draws its own
    // Move bar with Pin at the top of it: no other window ever sits over it
    let _ = app.emit("overlay:locked", locked);
    let p = w.outer_position().map_err(|e| e.to_string())?;
    let s = w.scale_factor().map_err(|e| e.to_string())?;
    Ok(Some(OverlayPos { x: p.x as f64 / s, y: p.y as f64 / s, px: p.x, py: p.y }))
}

#[derive(Serialize)]
struct OverlayArea {
    /// where the window's top left corner was before this call, in the screen's own pixels
    px: i32,
    py: i32,
    /// the screen it is on: its top left corner and its scale
    mx: i32,
    my: i32,
    scale: f64,
}

/// The overlay's blocks are laid out inside its window. To move them about (Move), the window covers its whole screen
/// (full); pinned, it goes back around them, its top left corner at px, py (the page then sizes it with overlay_fit).
#[tauri::command]
async fn overlay_area(app: AppHandle, full: bool, px: Option<i32>, py: Option<i32>) -> Result<OverlayArea, String> {
    let w = app.get_webview_window("overlay").ok_or("no overlay")?;
    let cur = w.outer_position().map_err(|e| e.to_string())?;
    let m = w.current_monitor().map_err(|e| e.to_string())?.ok_or("no screen")?;
    let (mp, ms) = (*m.position(), *m.size());
    if full {
        let _ = w.set_size(tauri::PhysicalSize::new(ms.width, ms.height));
        place_overlay(&w, mp.x, mp.y);
    } else if let (Some(x), Some(y)) = (px, py) {
        place_overlay(&w, x, y);
    }
    Ok(OverlayArea { px: cur.x, py: cur.y, mx: mp.x, my: mp.y, scale: m.scale_factor() })
}

// ---- The Move bar for the map ----
// While you move the map: a small window at the top middle of the screen it is on, with Pin and the cross. It is owned by
// the map window, and Windows keeps an owned window above its owner, so pressing on the map never puts the map over it.
// (The overlay draws its own bar: while you move it, it covers its screen.)

fn hint_open(app: &AppHandle, kind: &str, near: &tauri::WebviewWindow) {
    hint_close(app);
    let b = WebviewWindowBuilder::new(app, "movehint", WebviewUrl::App("move-hint.html".into()))
        .initialization_script(format!("window.__MOVE_KIND = '{kind}';"))
        .title("Nightreign move")
        .inner_size(10.0, 10.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        // shown as it's made and not focused, so it never takes the keyboard from the game
        .focused(false)
        .visible(true);
    let Ok(b) = b.parent(near) else { return };
    let Ok(w) = b.build() else { return };
    if let Ok(Some(m)) = near.current_monitor() {
        let _ = w.set_position(tauri::PhysicalPosition::new(m.position().x + m.size().width as i32 / 2, m.position().y));
    }
}

fn hint_close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("movehint") {
        let _ = w.destroy();
    }
}

/// The Move bar sizes its window to itself (logical pixels) and sits at the top middle of its screen.
#[tauri::command]
async fn hint_fit(app: AppHandle, w: f64, h: f64) -> Result<(), String> {
    let Some(win) = app.get_webview_window("movehint") else { return Ok(()) };
    let m = win.current_monitor().map_err(|e| e.to_string())?.ok_or("no screen")?;
    let s = m.scale_factor();
    let (pw, ph) = ((w.clamp(24.0, 1600.0) * s).round() as u32, (h.clamp(8.0, 200.0) * s).round() as u32);
    win.set_size(tauri::PhysicalSize::new(pw, ph)).map_err(|e| e.to_string())?;
    let x = m.position().x + (m.size().width as i32 - pw as i32) / 2;
    win.set_position(tauri::PhysicalPosition::new(x, m.position().y + (16.0 * s).round() as i32)).map_err(|e| e.to_string())
}

// ---- The map overlay ----
// A second transparent window, over the game's map: this run's bosses and castle on a grid. You line it up with the
// game's map once (Move, drag, stretch from the corner, Pin); then clicks go through it.

#[derive(Serialize)]
struct MapPos {
    px: i32,
    py: i32,
    w: u32,
    h: u32,
}

/// Opens the map overlay (or shows it again where it was). With no place yet it goes where the game draws its map at
/// 16:9: a square 68% of the screen's height, right of the middle (x 1092-1827, y 175-910 at 1920 x 1080).
#[tauri::command]
async fn map_show(app: AppHandle, px: Option<i32>, py: Option<i32>, w: Option<u32>, h: Option<u32>) -> Result<(), String> {
    // once made, the window stays up and the hotkey only shows or hides what it draws: on Windows every later show() of a
    // window makes it the active one, which takes the keyboard and mouse from the game for a moment
    if let Some(win) = app.get_webview_window("mapov") {
        let _ = app.emit("map:vis", true);
        if !win.is_visible().unwrap_or(true) {
            win.show().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(&app, "mapov", WebviewUrl::App("map-overlay.html".into()))
        .title("Nightreign map overlay")
        .inner_size(400.0, 400.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        // no resizable edges: only the corner button on the page changes its size
        .resizable(false)
        .shadow(false)
        // shown as it's made and not focused: the only show that doesn't take the focus (it is still empty and see-through
        // until it is placed below and the planner sends what to draw)
        .focused(false)
        .visible(true)
        .build()
        .map_err(|e| e.to_string())?;
    watch_crashes(&win);
    win.set_ignore_cursor_events(true).map_err(|e| e.to_string())?;
    let (x, y, ww, hh) = match (px, py, w, h) {
        (Some(x), Some(y), Some(w), Some(h)) => (x, y, w, h),
        _ => map_home(&win),
    };
    let _ = win.set_size(tauri::PhysicalSize::new(ww.max(64), hh.max(64)));
    let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    Ok(())
}

/// Where the game draws its map at 16:9: a square 68% of the screen's height, right of the middle.
fn map_home(win: &tauri::WebviewWindow) -> (i32, i32, u32, u32) {
    let m = win.primary_monitor().ok().flatten().or_else(|| win.current_monitor().ok().flatten());
    let (sw, sh, mx, my) = m.map(|m| (m.size().width as f64, m.size().height as f64, m.position().x, m.position().y)).unwrap_or((1920.0, 1080.0, 0, 0));
    let side = (sh * 735.0 / 1080.0).round();
    (mx + (sw / 2.0 + sh * 132.0 / 1080.0).round() as i32, my + (sh * 175.0 / 1080.0).round() as i32, side as u32, side as u32)
}

/// Reset on the Move bar: the map overlay goes back to where it starts (map_home).
#[tauri::command]
async fn map_reset(app: AppHandle) -> Result<(), String> {
    let Some(win) = app.get_webview_window("mapov") else { return Ok(()) };
    let (x, y, w, h) = map_home(&win);
    win.set_size(tauri::PhysicalSize::new(w, h)).map_err(|e| e.to_string())?;
    win.set_position(tauri::PhysicalPosition::new(x, y)).map_err(|e| e.to_string())
}

#[tauri::command]
async fn map_hide(app: AppHandle) -> Result<(), String> {
    match app.get_webview_window("mapov") {
        Some(w) => {
            let _ = w.set_ignore_cursor_events(true);
            hint_close(&app);
            let _ = app.emit("map:locked", true);
            // hidden by drawing nothing, not by hiding the window (see map_show)
            app.emit("map:vis", false).map_err(|e| e.to_string())
        }
        None => Ok(()),
    }
}

/// Unlocked, the map overlay takes the mouse so it can be dragged and stretched; locked, clicks go through to the game.
/// Returns where it is and its size, in screen pixels, so the page can remember them.
#[tauri::command]
async fn map_lock(app: AppHandle, locked: bool) -> Result<Option<MapPos>, String> {
    let Some(w) = app.get_webview_window("mapov") else { return Ok(None) };
    w.set_ignore_cursor_events(locked).map_err(|e| e.to_string())?;
    if !locked {
        let _ = w.set_focus();
    }
    if locked { hint_close(&app) } else { hint_open(&app, "map", &w) }
    let _ = app.emit("map:locked", locked);
    let p = w.outer_position().map_err(|e| e.to_string())?;
    let s = w.inner_size().map_err(|e| e.to_string())?;
    Ok(Some(MapPos { px: p.x, py: p.y, w: s.width, h: s.height }))
}

/// The key that shows or hides the map overlay (e.g. "F6"); an empty string turns it off.
#[tauri::command]
fn map_key(app: AppHandle, key: String) -> Result<(), String> {
    if let Ok(mut g) = app.state::<AppState>().hk_map.lock() {
        *g = key;
    }
    register_hotkeys(&app)
}

// ---- The app's own data in a file ----
// Everything the page keeps (relics, builds, presets, run history past the save's 100, settings) also goes to data.json in
// the app's folder, so it survives the WebView's storage being wiped. The page writes it on every change and reads it at start.

fn data_file(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d.join("data.json"))
}

#[tauri::command]
fn data_load(app: AppHandle) -> Result<Option<String>, String> {
    let f = data_file(&app)?;
    Ok(fs::read_to_string(f).ok())
}

#[tauri::command]
fn data_save(json: String, app: AppHandle) -> Result<(), String> {
    if json.len() > 64 * 1024 * 1024 {
        return Err("Too big".into());
    }
    serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?;
    let f = data_file(&app)?;
    // write beside it and swap, so a crash mid-write can't leave half a file
    let tmp = f.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes()).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &f).map_err(|e| e.to_string())
}

/// Settings > Data: everything the page keeps, to a file you pick (Save as), and back.
#[tauri::command]
async fn data_export(app: AppHandle, json: String, name: String) -> Result<Option<String>, String> {
    serde_json::from_str::<serde_json::Value>(&json).map_err(|e| e.to_string())?;
    let Some(chosen) = app.dialog().file().set_title("Save your Nightreign Companion data").set_file_name(&name).add_filter("Nightreign Companion data", &["json"]).blocking_save_file() else { return Ok(None) };
    let p = chosen.into_path().map_err(|e| e.to_string())?;
    fs::write(&p, json.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Some(p.to_string_lossy().into_owned()))
}

#[tauri::command]
async fn data_import(app: AppHandle) -> Result<Option<String>, String> {
    let Some(chosen) = app.dialog().file().set_title("Load Nightreign Companion data").add_filter("Nightreign Companion data", &["json"]).blocking_pick_file() else { return Ok(None) };
    let p = chosen.into_path().map_err(|e| e.to_string())?;
    if fs::metadata(&p).map(|m| m.len()).unwrap_or(0) > 64 * 1024 * 1024 {
        return Err("That file is too big to be the app's data".into());
    }
    fs::read_to_string(&p).map(Some).map_err(|e| e.to_string())
}

// ---- Save backups ----
// Copies of the save go to the app's own folder (…\AppData\Roaming\io.github.georgiyvovk.nightreign-relic-planner\backups).
// The save itself is only read; putting a backup back is left to the player (close the game, copy it over the save).
// index.json keeps, per copy: which save it came from, what was on it, why it was made, and whether it's pinned
// (pinned copies are never removed and don't count towards the limit).

#[derive(Serialize, Deserialize, Clone, Default)]
struct BackupMeta {
    src: String,
    label: String,
    reason: String,
    at: f64,
    hash: String,
    #[serde(default)]
    pinned: bool,
}

#[derive(Serialize)]
struct BackupItem {
    name: String,
    size: u64,
    #[serde(flatten)]
    meta: BackupMeta,
}

#[derive(Serialize)]
struct BackupResult {
    name: String,
    skipped: bool,
    at: f64,
}

#[derive(Serialize)]
struct BackupStateOut {
    latest: Option<f64>,
    current: bool,
}

fn backup_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let d = app.path().app_data_dir().map_err(|e| e.to_string())?.join("backups");
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    Ok(d)
}

/// A backup is a folder named by when and why it was made ("2026.12.03_10-55_manual", so they sort by name) holding the save under its own
/// name (NR0000.sl2), so putting it back is copying that file over. Each game's save has its own folder for them (Vanilla, Seamless,
/// Daybreak). The list keys it as "Vanilla/folder/NR0000.sl2".
fn bk_kind(file: &str) -> &'static str {
    let f = file.to_ascii_lowercase();
    if f.ends_with(".co2") {
        "Seamless"
    } else if f.ends_with(".db2") {
        "Daybreak"
    } else {
        "Vanilla"
    }
}

fn bk_path(dir: &Path, key: &str) -> PathBuf {
    key.split('/').fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// "2026.12.03_10-55_manual" from a stamp ("2026-12-03 10-55-12") and why (the tray's copy is a manual one)
fn folder_name(stamp: &str, reason: &str) -> String {
    let r = if reason == "tray" || reason.is_empty() { "manual" } else { reason };
    if stamp.len() >= 16 && stamp.is_char_boundary(16) {
        let (y, mo, d, h, mi) = (&stamp[0..4], &stamp[5..7], &stamp[8..10], &stamp[11..13], &stamp[14..16]);
        format!("{}.{}.{}_{}-{}_{}", y, mo, d, h, mi, r)
    } else {
        format!("{}_{}", stamp.replace(' ', "_"), r)
    }
}

/// The folder a new copy goes in, made unique with "_2", "_3"…
fn bk_folder(dir: &Path, base: &str) -> String {
    let mut f = base.to_string();
    let mut n = 2;
    while dir.join(&f).exists() {
        f = format!("{}_{}", base, n);
        n += 1;
    }
    f
}

fn load_index(dir: &Path) -> BTreeMap<String, BackupMeta> {
    let mut idx: BTreeMap<String, BackupMeta> =
        fs::read_to_string(dir.join("index.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    // copies named any earlier way move into a folder named the new way, the save inside under its own name:
    // "NR0000 2026-12-01 03-26-05 manual.sl2", "2026-12-01 03-26-05/", "03.12.2026_10-55_manual/", "03.12.2026 10-55 manual/",
    // "2026.12.03 10-55 manual (2) pinned/" (spaces, up to 0.106)
    let new_fmt = |f: &str| f.len() >= 10 && f.as_bytes()[..10].iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'.' } else { c.is_ascii_digit() });
    let in_kind = |k: &str| k.split('/').count() == 3 && matches!(k.split('/').next(), Some("Vanilla" | "Seamless" | "Daybreak"));
    let old_fmt = |k: &str| !in_kind(k) && (!k.contains('/') || !k.split('/').next().is_some_and(|f| new_fmt(f) && !f.contains(' ')));
    let flat: Vec<String> = idx.keys().filter(|k| old_fmt(k)).cloned().collect();
    let mut moved = false;
    for old in flat {
        let Some(m) = idx.remove(&old) else { continue };
        let src_name = Path::new(&m.src).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "NR0000.sl2".into());
        let src_stem = Path::new(&src_name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        // a folder from 0.88.1 or 0.88.2 ("03.12.2026_10-55_manual", "2026.12.03 10-55 manual"): spaces, the year first
        let day_first = old.split('/').next().filter(|f| old.contains('/') && f.len() >= 10 && f.as_bytes()[2] == b'.' && f.as_bytes()[5] == b'.').map(|f| {
            let f = f.replace('_', " ");
            format!("{}.{}.{}{}", &f[6..10], &f[3..5], &f[0..2], &f[10..])
        });
        let stamp = if let Some((f, _)) = old.split_once('/') {
            f.to_string()
        } else {
            let stem = Path::new(&old).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| old.clone());
            stem.strip_prefix(&format!("{} ", src_stem)).unwrap_or(&stem).to_string()
        };
        let year_first = old.split('/').next().filter(|f| old.contains('/') && new_fmt(f)).map(|f| f.to_string());
        let folder = bk_folder(dir, &underscored(&day_first.or(year_first).unwrap_or_else(|| folder_name(&stamp, &m.reason))));
        let key = format!("{}/{}", folder, src_name);
        let from = bk_path(dir, &old);
        if fs::create_dir_all(dir.join(&folder)).is_ok() && fs::rename(&from, bk_path(dir, &key)).is_ok() {
            if old.contains('/') {
                if let Some(d) = from.parent() {
                    let _ = fs::remove_dir(d);
                }
            }
            idx.insert(key, m);
            moved = true;
        } else {
            idx.insert(old, m);
        }
    }
    // copies from before 0.114.61 ("folder/NR0000.sl2") move into their game's folder
    let flat2: Vec<String> = idx.keys().filter(|k| !in_kind(k) && k.split('/').count() == 2).cloned().collect();
    for old in flat2 {
        let Some(m) = idx.remove(&old) else { continue };
        let (folder, file) = old.split_once('/').unwrap_or((&old, ""));
        let kind = bk_kind(file);
        let to = bk_folder(&dir.join(kind), folder);
        let key = format!("{}/{}/{}", kind, to, file);
        if fs::create_dir_all(dir.join(kind)).is_ok() && fs::rename(dir.join(folder), dir.join(kind).join(&to)).is_ok() {
            idx.insert(key, m);
        } else {
            idx.insert(old, m);
        }
        moved = true;
    }
    // copies the player deleted by hand leave the list
    idx.retain(|key, _| bk_path(dir, key).is_file());
    if moved {
        save_index(dir, &idx);
    }
    idx
}

/// "2026.12.03 10-55 manual (2) pinned" the way folders are named now: "2026.12.03_10-55_manual_2_pinned"
fn underscored(f: &str) -> String {
    f.replace(" (", "_").replace(')', "").replace(' ', "_")
}

fn save_index(dir: &Path, idx: &BTreeMap<String, BackupMeta>) {
    let _ = fs::write(dir.join("index.json"), serde_json::to_string_pretty(idx).unwrap_or_default());
}

/// FNV-1a: a fingerprint of the save, so the same save isn't copied twice in a row
fn fingerprint(b: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for x in b {
        h ^= *x as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

/// "2026-12-01 03-26-05" in the player's local time (tz_min: minutes east of UTC)
fn stamp_name(ms: f64, tz_min: i64) -> String {
    let secs = (ms / 1000.0) as i64 + tz_min * 60;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // days since 1970-01-01 to a date (Howard Hinnant's civil_from_days)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

fn is_manual(m: &BackupMeta) -> bool {
    m.reason == "manual" || m.reason == "tray"
}

/// Removes the oldest copies past their limit (0 = no limit): automatic ones (runs, victories, start, close) past `max`,
/// the ones made by hand (the button, the tray) past `max_manual`. Pinned ones never go and count toward neither.
/// Each save has its own limits: copies of the Daybreak save don't push out the vanilla save's.
fn prune(dir: &Path, idx: &mut BTreeMap<String, BackupMeta>, max: u32, max_manual: u32) {
    let srcs: std::collections::BTreeSet<String> = idx.values().map(|m| m.src.clone()).collect();
    for src in srcs {
        for (manual, limit) in [(false, max), (true, max_manual)] {
            if limit > 0 {
                prune_some(dir, idx, limit, |m| m.src == src && is_manual(m) == manual);
            }
        }
    }
}

fn prune_some(dir: &Path, idx: &mut BTreeMap<String, BackupMeta>, limit: u32, of: impl Fn(&BackupMeta) -> bool) {
    let mut free: Vec<(String, f64)> = idx.iter().filter(|(_, m)| !m.pinned && of(m)).map(|(n, m)| (n.clone(), m.at)).collect();
    free.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    for (key, _) in free.into_iter().skip(limit as usize) {
        let f = bk_path(dir, &key);
        let _ = fs::remove_file(&f);
        // and its folder, once nothing else is in it
        if key.contains('/') {
            if let Some(d) = f.parent() {
                let _ = fs::remove_dir(d);
            }
        }
        idx.remove(&key);
    }
}

fn do_backup(app: &AppHandle, src: &Path, reason: &str, label: &str, max: u32, tz_min: i64, max_manual: u32) -> Result<BackupResult, String> {
    let bytes = fs::read(src).map_err(|e| e.to_string())?;
    let hash = fingerprint(&bytes);
    let dir = backup_dir(app)?;
    let mut idx = load_index(&dir);
    let src_s = src.to_string_lossy().to_string();
    // the newest copy of this save is already this exact save: nothing to do
    if let Some((name, m)) = idx.iter().filter(|(_, m)| m.src == src_s).max_by(|a, b| a.1.at.partial_cmp(&b.1.at).unwrap_or(std::cmp::Ordering::Equal)) {
        if m.hash == hash {
            return Ok(BackupResult { name: name.clone(), skipped: true, at: m.at });
        }
    }
    let at = now_ms();
    let file = src.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "NR0000.sl2".into());
    let kind = bk_kind(&file);
    let folder = format!("{}/{}", kind, bk_folder(&dir.join(kind), &folder_name(&stamp_name(at, tz_min), reason)));
    fs::create_dir_all(bk_path(&dir, &folder)).map_err(|e| e.to_string())?;
    let name = format!("{}/{}", folder, file);
    fs::write(bk_path(&dir, &name), &bytes).map_err(|e| e.to_string())?;
    idx.insert(name.clone(), BackupMeta { src: src_s, label: label.into(), reason: reason.into(), at, hash, pinned: false });
    prune(&dir, &mut idx, max, max_manual);
    save_index(&dir, &idx);
    Ok(BackupResult { name, skipped: false, at })
}

/// What the app should copy on close and from the tray, kept up to date by the page.
#[tauri::command]
fn backup_config(path: String, label: String, on_close: bool, max: u32, tz_min: i64, max_manual: Option<u32>, state: State<AppState>) {
    let ok = readable(Path::new(&path), &state);
    if let Ok(mut c) = state.backup.lock() {
        *c = BackupCfg { path: if ok { path } else { String::new() }, label, on_close, max, tz_min, max_manual: max_manual.unwrap_or(0) };
    }
}

#[tauri::command]
fn backup_now(path: String, reason: String, label: String, max: u32, tz_min: i64, max_manual: Option<u32>, app: AppHandle, state: State<AppState>) -> Result<BackupResult, String> {
    let p = PathBuf::from(&path);
    if !readable(&p, &state) {
        return Err("Not allowed".into());
    }
    let reason: String = reason.chars().filter(|c| c.is_ascii_alphanumeric()).take(12).collect();
    do_backup(&app, &p, if reason.is_empty() { "manual" } else { &reason }, &label, max, tz_min, max_manual.unwrap_or(0))
}

/// Settings > Backups: one copy's bytes, so the page can show what's in it (characters, relics, runs).
/// Only names the backup list knows, read from the backups folder.
#[tauri::command]
fn backup_read(app: AppHandle, name: String) -> Result<Response, String> {
    let dir = backup_dir(&app)?;
    if name.contains('\\') || name.contains("..") || !load_index(&dir).contains_key(&name) {
        return Err("No such backup".into());
    }
    fs::read(bk_path(&dir, &name)).map(Response::new).map_err(|e| e.to_string())
}

#[tauri::command]
fn backup_list(app: AppHandle) -> Result<Vec<BackupItem>, String> {
    let dir = backup_dir(&app)?;
    let idx = load_index(&dir);
    save_index(&dir, &idx);
    let mut out: Vec<BackupItem> = idx
        .into_iter()
        .map(|(name, meta)| BackupItem { size: fs::metadata(bk_path(&dir, &name)).map(|m| m.len()).unwrap_or(0), name, meta })
        .collect();
    out.sort_by(|a, b| b.meta.at.partial_cmp(&a.meta.at).unwrap_or(std::cmp::Ordering::Equal));
    Ok(out)
}

/// A pinned copy's folder says so at the end ("2026.12.03 10-55 manual pinned"), so it shows in Explorer too.
fn pin_folder(f: &str, pinned: bool) -> String {
    let base = f.strip_suffix("_pinned").unwrap_or(f);
    if pinned {
        format!("{}_pinned", base)
    } else {
        base.to_string()
    }
}

/// Pins or unpins a copy and renames its folder to match; gives back the copy's name after that
/// (the old one when the folder can't be renamed right now, e.g. a file in it is open).
#[tauri::command]
fn backup_pin(name: String, pinned: bool, app: AppHandle) -> Result<String, String> {
    let dir = backup_dir(&app)?;
    let mut idx = load_index(&dir);
    let mut m = idx.remove(&name).ok_or("No such backup")?;
    m.pinned = pinned;
    let mut key = name.clone();
    if let Some((path, file)) = name.rsplit_once('/') {
        let (kind, folder) = path.rsplit_once('/').map(|(k, f)| (Some(k), f)).unwrap_or((None, path));
        let base = kind.map(|k| bk_path(&dir, k)).unwrap_or_else(|| dir.clone());
        let want = pin_folder(folder, pinned);
        if want != folder {
            let to = bk_folder(&base, &want);
            if fs::rename(base.join(folder), base.join(&to)).is_ok() {
                key = match kind { Some(k) => format!("{}/{}/{}", k, to, file), None => format!("{}/{}", to, file) };
            }
        }
    }
    idx.insert(key.clone(), m);
    save_index(&dir, &idx);
    Ok(key)
}

/// Applies a new limit right away (the oldest unpinned copies past it go).
#[tauri::command]
fn backup_prune(max: u32, max_manual: Option<u32>, app: AppHandle) -> Result<(), String> {
    let dir = backup_dir(&app)?;
    let mut idx = load_index(&dir);
    prune(&dir, &mut idx, max, max_manual.unwrap_or(0));
    save_index(&dir, &idx);
    Ok(())
}

/// When this save was last copied, and whether that copy is the save as it is now.
#[tauri::command]
fn backup_state(path: String, app: AppHandle, state: State<AppState>) -> Result<BackupStateOut, String> {
    let p = PathBuf::from(&path);
    if !readable(&p, &state) {
        return Err("Not allowed".into());
    }
    let dir = backup_dir(&app)?;
    let idx = load_index(&dir);
    let latest = idx.values().filter(|m| m.src == path).max_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal)).cloned();
    let current = match (&latest, fs::read(&p)) {
        (Some(m), Ok(b)) => m.hash == fingerprint(&b),
        _ => false,
    };
    Ok(BackupStateOut { latest: latest.map(|m| m.at), current })
}

/// Opens the backups folder in Explorer: the loaded save's own folder in it, when the page says which save (the path is the app's own).
#[tauri::command]
fn open_backups(app: AppHandle, file: Option<String>) -> Result<(), String> {
    // the loaded save's own folder (Vanilla, Seamless or Daybreak), by its file's extension only
    let dir = match file.as_deref().map(|f| Path::new(f).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()) {
        Some(name) if !name.is_empty() => {
            let d = backup_dir(&app)?.join(bk_kind(&name));
            fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            d
        }
        _ => backup_dir(&app)?,
    };
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&dir).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&dir).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(&dir).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// Opens the backups folder with this backup picked out in Explorer.
#[tauri::command]
fn backup_reveal(app: AppHandle, name: String) -> Result<(), String> {
    let dir = backup_dir(&app)?;
    if name.contains('\\') || name.contains("..") || !load_index(&dir).contains_key(&name) {
        return Err("No such backup".into());
    }
    let path = bk_path(&dir, &name);
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        // the name has spaces: quoted by hand, since explorer reads /select, itself
        std::process::Command::new("explorer").raw_arg(format!("/select,\"{}\"", path.display())).spawn()
    };
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg("-R").arg(&path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(&dir).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// A backup the app makes by itself (closing, the tray): with what the page last told it.
fn backup_from_config(app: &AppHandle, reason: &str, only_if_on_close: bool) {
    let cfg = app.state::<AppState>().backup.lock().map(|c| c.clone()).unwrap_or_default();
    if cfg.path.is_empty() || (only_if_on_close && !cfg.on_close) {
        return;
    }
    let r = do_backup(app, Path::new(&cfg.path), reason, &cfg.label, cfg.max, cfg.tz_min, cfg.max_manual);
    let _ = app.emit("backup:done", r.ok().map(|x| x.skipped));
}

const RELEASES: &str = "https://github.com/GeorgiyVovk/nightreign-relic-planner/releases/latest";

/// Opens the app's latest release page in the default browser, for Settings > Updates.
/// The address is fixed here; the page passes nothing.
#[tauri::command]
fn open_releases() -> Result<(), String> {
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(RELEASES).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(RELEASES).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(RELEASES).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

/// The installer puts an uninstaller next to the app; the portable exe has none, and can't update itself.
#[tauri::command]
fn app_installed() -> bool {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("uninstall.exe").is_file())).unwrap_or(false)
}

#[derive(Serialize)]
struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

/// Asks the release's latest.json whether a newer, signed version is out.
#[tauri::command]
async fn update_check(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let found = app.updater().map_err(|e| e.to_string())?.check().await.map_err(|e| e.to_string())?;
    Ok(found.map(|u| UpdateInfo { version: u.version.clone(), notes: u.body.clone() }))
}

/// Downloads the new version, checks its signature against the key built into the app, and runs its installer;
/// the page hears the download's progress as "update:progress" (bytes so far, total). Windows closes the app
/// to install; elsewhere it restarts.
#[tauri::command]
async fn update_install(app: AppHandle, version: Option<String>) -> Result<(), String> {
    // the version the page found: its own release's latest.json, not ".../releases/latest/...", which GitHub can
    // still answer with the release before for a minute or two after a new one comes out
    let ver = version.filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'));
    let updater = match ver {
        Some(v) => {
            let url = tauri::Url::parse(&format!("https://github.com/GeorgiyVovk/nightreign-relic-planner/releases/download/v{v}/latest.json")).map_err(|e| e.to_string())?;
            app.updater_builder().endpoints(vec![url]).map_err(|e| e.to_string())?.build().map_err(|e| e.to_string())?
        }
        None => app.updater().map_err(|e| e.to_string())?,
    };
    let found = updater.check().await.map_err(|e| e.to_string())?;
    let Some(update) = found else { return Err("GitHub isn't handing out this update yet; try again in a minute".into()) };
    let (tx, mut got) = (app.clone(), 0u64);
    update
        .download_and_install(
            move |chunk, total| {
                got += chunk as u64;
                let _ = tx.emit("update:progress", (got, total));
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    app.restart();
}

/// The overlay page asks for the size its card needs: always the height, and the width only for
/// simple mode's bare square (otherwise the usual width). Settings > Overlay > Size can make the card up to twice as big.
#[tauri::command]
async fn overlay_fit(app: AppHandle, h: f64, w: Option<f64>) -> Result<(), String> {
    let Some(win) = app.get_webview_window("overlay") else { return Ok(()) };
    // as big as the blocks need, up to its screen and a bit past it (a block left hanging over an edge): blocks placed
    // apart, in the screen's corners, all show
    let (mw, mh) = win
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| (m.size().width as f64 / m.scale_factor() + 400.0, m.size().height as f64 / m.scale_factor() + 400.0))
        .unwrap_or((4000.0, 2400.0));
    let w = w.unwrap_or(OVERLAY_W).clamp(24.0, mw);
    win.set_size(tauri::LogicalSize::new(w, h.clamp(8.0, mh))).map_err(|e| e.to_string())
}

/// One global hotkey (e.g. "F8"); an empty string turns it off.
#[tauri::command]
fn overlay_hotkey(app: AppHandle, key: String) -> Result<(), String> {
    if let Ok(mut g) = app.state::<AppState>().hk_timer.lock() {
        *g = key;
    }
    register_hotkeys(&app)
}

/// The key that shows or hides the overlay (e.g. "F9"); an empty string turns it off. It stays registered while the
/// overlay is hidden, so it can bring it back.
#[tauri::command]
fn overlay_toggle_key(app: AppHandle, key: String) -> Result<(), String> {
    if let Ok(mut g) = app.state::<AppState>().hk_toggle.lock() {
        *g = key;
    }
    register_hotkeys(&app)
}

/// The day timer's key (e.g. "F7"); an empty string turns it off.
#[tauri::command]
fn overlay_day_key(app: AppHandle, key: String) -> Result<(), String> {
    if let Ok(mut g) = app.state::<AppState>().hk_day.lock() {
        *g = key;
    }
    register_hotkeys(&app)
}

/// The key that stops the Dreglord timer (e.g. "Shift+F8"); an empty string turns it off.
#[tauri::command]
fn overlay_stop_key(app: AppHandle, key: String) -> Result<(), String> {
    if let Ok(mut g) = app.state::<AppState>().hk_stop.lock() {
        *g = key;
    }
    register_hotkeys(&app)
}

/// Registers the overlay hotkeys afresh: the show/hide key, the timer's start key, the day timer's key and the timer's
/// stop key, each unless it is the same key as one before it.
fn register_hotkeys(app: &AppHandle) -> Result<(), String> {
    let st = app.state::<AppState>();
    let timer = st.hk_timer.lock().map(|g| g.clone()).unwrap_or_default();
    let toggle = st.hk_toggle.lock().map(|g| g.clone()).unwrap_or_default();
    let day = st.hk_day.lock().map(|g| g.clone()).unwrap_or_default();
    let gs = app.global_shortcut();
    gs.unregister_all().map_err(|e| e.to_string())?;
    let mut toggle_sc = None;
    if !toggle.is_empty() {
        let sc: Shortcut = toggle.parse().map_err(|_| format!("Unknown key: {toggle}"))?;
        gs.register(sc).map_err(|e| e.to_string())?;
        toggle_sc = Some(sc);
    }
    if let Ok(mut g) = st.toggle_sc.lock() {
        *g = toggle_sc;
    }
    if !timer.is_empty() && timer != toggle {
        let sc: Shortcut = timer.parse().map_err(|_| format!("Unknown key: {timer}"))?;
        gs.register(sc).map_err(|e| e.to_string())?;
    }
    let mut day_sc = None;
    if !day.is_empty() && day != toggle && day != timer {
        let sc: Shortcut = day.parse().map_err(|_| format!("Unknown key: {day}"))?;
        gs.register(sc).map_err(|e| e.to_string())?;
        day_sc = Some(sc);
    }
    if let Ok(mut g) = st.day_sc.lock() {
        *g = day_sc;
    }
    let stop = st.hk_stop.lock().map(|g| g.clone()).unwrap_or_default();
    let mut stop_sc = None;
    if !stop.is_empty() && stop != toggle && stop != timer && stop != day {
        let sc: Shortcut = stop.parse().map_err(|_| format!("Unknown key: {stop}"))?;
        gs.register(sc).map_err(|e| e.to_string())?;
        stop_sc = Some(sc);
    }
    if let Ok(mut g) = st.stop_sc.lock() {
        *g = stop_sc;
    }
    let mkey = st.hk_map.lock().map(|g| g.clone()).unwrap_or_default();
    let mut map_sc = None;
    if !mkey.is_empty() && mkey != toggle && mkey != timer && mkey != day && mkey != stop {
        let sc: Shortcut = mkey.parse().map_err(|_| format!("Unknown key: {mkey}"))?;
        gs.register(sc).map_err(|e| e.to_string())?;
        map_sc = Some(sc);
    }
    if let Ok(mut g) = st.map_sc.lock() {
        *g = map_sc;
    }
    Ok(())
}

/// The page says what the close and minimize buttons should do (Settings > App), at start and when it changes.
#[tauri::command]
fn app_tray(app: AppHandle, close: bool, min: bool) {
    let st = app.state::<AppState>();
    st.close_to_tray.store(close, Ordering::SeqCst);
    st.min_to_tray.store(min, Ordering::SeqCst);
}

/// A marker in the app's folder: the last run ended in a WebView2 crash while you were elsewhere (in the game), so the
/// restart stays in the tray instead of jumping over the game. It holds when that happened; one older than a minute is stale.
fn quiet_restart_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("restart-quietly"))
}

/// Listens for WebView2's processes dying under a window. The page's own process (renderer): reload it. The browser
/// process that runs every window: nothing in this run can draw any more (the window goes blank, the overlay stops),
/// so the app starts again; quietly in the tray when you weren't in the planner, so it doesn't jump over the game.
/// Three crashes within a few minutes: it stays down rather than restart in a loop.
#[cfg(windows)]
fn watch_crashes(w: &tauri::WebviewWindow) {
    use webview2_com::{
        Microsoft::Web::WebView2::Win32::{
            COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        },
        ProcessFailedEventHandler,
    };
    let app = w.app_handle().clone();
    let _ = w.with_webview(move |pw| {
        let Ok(core) = (unsafe { pw.controller().CoreWebView2() }) else { return };
        let mut token = 0i64;
        let _ = unsafe { core.add_ProcessFailed(
            &ProcessFailedEventHandler::create(Box::new(move |sender, args| {
                let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                if let Some(a) = args {
                    let _ = unsafe { a.ProcessFailedKind(&mut kind) };
                }
                if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                    if let Some(s) = sender {
                        let _ = unsafe { s.Reload() };
                    }
                } else if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED {
                    restart_after_crash(&app);
                }
                Ok(())
            })),
            &mut token,
        ) };
    });
}
#[cfg(not(windows))]
fn watch_crashes(_w: &tauri::WebviewWindow) {}

#[cfg_attr(not(windows), allow(dead_code))]
static RESTARTING: AtomicBool = AtomicBool::new(false);
#[cfg_attr(not(windows), allow(dead_code))]
fn restart_after_crash(app: &AppHandle) {
    // every window hears the browser process die: restart once
    if RESTARTING.swap(true, Ordering::SeqCst) {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let Some(dir) = app.path().app_data_dir().ok() else { return };
    let _ = fs::create_dir_all(&dir);
    // the last crashes, so a crash on every start can't loop
    let log = dir.join("crash-restarts");
    let mut times: Vec<u64> = fs::read_to_string(&log)
        .unwrap_or_default()
        .split_whitespace()
        .filter_map(|t| t.parse().ok())
        .filter(|t| now.saturating_sub(*t) < 300)
        .collect();
    times.push(now);
    let _ = fs::write(&log, times.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" "));
    if times.len() > 3 {
        return;
    }
    if !app.state::<AppState>().main_focused.load(Ordering::SeqCst) {
        if let Some(f) = quiet_restart_file(app) {
            let _ = fs::write(f, now.to_string());
        }
    }
    app.request_restart();
}

/// Start with Windows (Settings > Window, and the tray menu). The Run entry in the registry is the plugin's; it starts the
/// app with --autostart. A marker in the app's folder says to stay in the tray then instead of opening the window.
fn start_in_tray_file(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join("start-in-tray"))
}

#[derive(serde::Serialize, Clone)]
struct Autostart {
    on: bool,
    tray: bool,
}

fn autostart_now(app: &AppHandle) -> Autostart {
    use tauri_plugin_autostart::ManagerExt;
    Autostart {
        on: app.autolaunch().is_enabled().unwrap_or(false),
        tray: start_in_tray_file(app).map(|f| f.exists()).unwrap_or(false),
    }
}

/// The tray menu's Start with Windows tick, kept in step with the setting.
struct AutostartItem(CheckMenuItem<tauri::Wry>);

fn autostart_changed(app: &AppHandle) -> Autostart {
    let a = autostart_now(app);
    if let Some(item) = app.try_state::<AutostartItem>() {
        let _ = item.0.set_checked(a.on);
    }
    let _ = app.emit("autostart:changed", a.clone());
    a
}

#[tauri::command]
fn autostart_get(app: AppHandle) -> Autostart {
    autostart_now(&app)
}

#[tauri::command]
fn autostart_set(app: AppHandle, on: bool, tray: bool) -> Result<Autostart, String> {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    if on { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    if let Some(f) = start_in_tray_file(&app) {
        if tray {
            if let Some(d) = f.parent() {
                let _ = fs::create_dir_all(d);
            }
            fs::write(&f, "1").map_err(|e| e.to_string())?;
        } else {
            let _ = fs::remove_file(&f);
        }
    }
    Ok(autostart_changed(&app))
}

/// Brings the planner back from the tray (or the taskbar) to the front.
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// The tray icon: a left click opens the planner; the menu opens it, shows or hides the overlay (as its hotkey does)
/// and quits, which closes the app for real whatever the close button does.
fn make_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Nightreign Companion", true, None::<&str>)?;
    let backup = MenuItem::with_id(app, "backup", "Back up the save now", true, None::<&str>)?;
    let overlay = MenuItem::with_id(app, "overlay", "Show or hide the overlay", true, None::<&str>)?;
    let auto = CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, autostart_now(app.handle()).on, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &overlay, &backup, &PredefinedMenuItem::separator(app)?, &auto, &PredefinedMenuItem::separator(app)?, &quit])?;
    app.manage(AutostartItem(auto));
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("Nightreign Companion")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "open" => show_main(app),
            "overlay" => {
                let _ = app.emit("overlay:toggle", ());
            }
            "backup" => backup_from_config(app, "tray", false),
            "autostart" => {
                use tauri_plugin_autostart::ManagerExt;
                let al = app.autolaunch();
                let _ = if al.is_enabled().unwrap_or(false) { al.disable() } else { al.enable() };
                autostart_changed(app);
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

/// Keeps the planner window inside its screen's usable area, so the taskbar stays visible. A window too big for the
/// screen (the default size on a small or scaled screen) shrinks to fit and is centred; one that only hangs over an
/// edge moves back in.
fn fit_to_screen(win: &tauri::WebviewWindow) {
    if win.is_maximized().unwrap_or(false) || win.is_fullscreen().unwrap_or(false) {
        return;
    }
    let mon = match win.current_monitor() {
        Ok(Some(m)) => m,
        _ => match win.primary_monitor() {
            Ok(Some(m)) => m,
            _ => return,
        },
    };
    let wa = *mon.work_area();
    let (Ok(outer), Ok(inner), Ok(pos)) = (win.outer_size(), win.inner_size(), win.outer_position()) else { return };
    let (ax, ay, aw, ah) = (wa.position.x, wa.position.y, wa.size.width as i32, wa.size.height as i32);
    if aw <= 0 || ah <= 0 {
        return;
    }
    let (w, h) = (outer.width as i32, outer.height as i32);
    if w > aw || h > ah {
        let (w, h) = (w.min(aw * 94 / 100), h.min(ah * 94 / 100));
        // set_size takes the inner size: take off the title bar and borders
        let (fw, fh) = (outer.width as i32 - inner.width as i32, outer.height as i32 - inner.height as i32);
        let _ = win.set_size(tauri::PhysicalSize::new((w - fw).max(1) as u32, (h - fh).max(1) as u32));
        let _ = win.set_position(tauri::PhysicalPosition::new(ax + (aw - w) / 2, ay + (ah - h) / 2));
        return;
    }
    let (x, y) = (pos.x.clamp(ax, ax + aw - w), pos.y.clamp(ay, ay + ah - h));
    if (x, y) != (pos.x, pos.y) {
        let _ = win.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

fn main() {
    tauri::Builder::default()
        // starting the app again while it runs (say, hidden in the tray) brings back the one that's open
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        // the planner window opens where and as big as you left it (maximized too); the overlay places itself
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_denylist(&["overlay", "mapov", "movehint"])
                .build(),
        )
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                // the show/hide key goes to the planner (it keeps the overlay's on/off), the timers' keys to the overlay
                .with_handler(|app, shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        let st = app.state::<AppState>();
                        let toggle = st.toggle_sc.lock().map(|g| *g == Some(*shortcut)).unwrap_or(false);
                        let day = st.day_sc.lock().map(|g| *g == Some(*shortcut)).unwrap_or(false);
                        let stop = st.stop_sc.lock().map(|g| *g == Some(*shortcut)).unwrap_or(false);
                        if st.map_sc.lock().map(|g| *g == Some(*shortcut)).unwrap_or(false) {
                            let _ = app.emit("map:toggle", ());
                            return;
                        }
                        let _ = app.emit(if toggle { "overlay:toggle" } else if day { "overlay:day" } else if stop { "overlay:stopkey" } else { "overlay:hotkey" }, ());
                    }
                })
                .build(),
        )
        // closing the planner closes the overlay too, unless Settings > App sends it to the tray
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            let st = window.app_handle().state::<AppState>();
            match event {
                WindowEvent::Focused(f) => st.main_focused.store(*f, Ordering::SeqCst),
                WindowEvent::CloseRequested { api, .. } if st.close_to_tray.load(Ordering::SeqCst) => {
                    api.prevent_close();
                    let _ = window.hide();
                }
                WindowEvent::Resized(_) if st.min_to_tray.load(Ordering::SeqCst) && window.is_minimized().unwrap_or(false) => {
                    let _ = window.hide();
                }
                WindowEvent::Destroyed => window.app_handle().exit(0),
                _ => {}
            }
        })
        .manage(AppState::default())
        .setup(|app| {
            make_tray(app)?;
            // the window starts hidden, so it can stay in the tray after a crash while you were in the game
            if let Some(win) = app.get_webview_window("main") {
                fit_to_screen(&win);
                watch_crashes(&win);
                let quiet = quiet_restart_file(app.handle()).and_then(|f| {
                    let t = fs::read_to_string(&f).ok();
                    let _ = fs::remove_file(&f);
                    t
                });
                let now = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let fresh = quiet.and_then(|t| t.trim().parse::<u64>().ok()).map(|t| now.saturating_sub(t) < 60).unwrap_or(false);
                // started with Windows, set to stay in the tray: the window opens from the tray icon
                let tray_start = std::env::args().any(|a| a == "--autostart") && autostart_now(app.handle()).tray;
                if !fresh && !tray_start {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            if let Some(file) = picked_file(app.handle()) {
                if let Ok(text) = fs::read_to_string(file) {
                    if let Ok(list) = serde_json::from_str::<Vec<String>>(&text) {
                        if let Ok(mut picked) = app.state::<AppState>().picked.lock() {
                            picked.extend(list.into_iter().map(PathBuf::from));
                        }
                    }
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![list_saves, read_save, pick_save, watch_save, overlay_show, overlay_hide, overlay_lock, overlay_area, overlay_fit, overlay_hotkey, overlay_toggle_key, overlay_day_key, overlay_stop_key, map_show, map_hide, map_lock, map_reset, hint_fit,
            obs_set, twitch_auth, twitch_open, map_key, app_tray, autostart_get, autostart_set, open_releases, app_installed, update_check, update_install, backup_config, backup_now, backup_list, backup_read, backup_pin, backup_prune, backup_state, open_backups, backup_reveal, data_load, data_save, data_export, data_import, discord_presence, discord_post, feedback_send, feedback_ready, game_running])
        .build(tauri::generate_context!())
        .expect("error while running Nightreign Companion")
        // closing the app for real (Quit, or the close button when it doesn't hide in the tray): a copy of the save first
        .run(|app, ev| {
            if let tauri::RunEvent::Exit = ev {
                backup_from_config(app, "close", true);
            }
        });
}

/// Whether the game is running (a process named nightreign.exe), so a run the save still holds after the game was closed
/// isn't shown as going on. One look at the process list, a few milliseconds; the page asks every 10 seconds, and only
/// while the save has a run. Off Windows it can't tell and says yes.
#[tauri::command]
fn game_running() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return true;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut found = false;
            let mut ok = Process32FirstW(snap, &mut e) != 0;
            while ok {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case("nightreign.exe") {
                    found = true;
                    break;
                }
                ok = Process32NextW(snap, &mut e) != 0;
            }
            CloseHandle(snap);
            found
        }
    }
    #[cfg(not(windows))]
    {
        true
    }
}

/// The app's application id on Discord (Developer Portal), for Rich Presence.
const DISCORD_APP_ID: &str = "1579379290691338250";

/// The status's pictures, as the page names them (each an Art Assets key or an https link).
#[derive(serde::Deserialize, Default)]
struct DiscordArt {
    large: Option<String>,
    large_text: Option<String>,
    small: Option<String>,
    small_text: Option<String>,
}

/// Sets the Discord status line: details over state, and a "for 12:34" clock from start (Unix seconds), with its pictures.
/// No details clears it. Quietly does nothing when Discord isn't running; tries again next time.
#[tauri::command]
async fn discord_presence(details: Option<String>, state: Option<String>, start: Option<i64>, party: Option<[i32; 2]>, art: Option<DiscordArt>, app: AppHandle) -> Result<(), String> {
    use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
    let st = app.state::<AppState>();
    let mut slot = st.discord.lock().map_err(|e| e.to_string())?;
    let Some(details) = details.filter(|d| !d.is_empty()) else {
        if let Some(mut c) = slot.take() {
            let _ = c.clear_activity();
            let _ = c.close();
        }
        return Ok(());
    };
    if slot.is_none() {
        let mut c = DiscordIpcClient::new(DISCORD_APP_ID).map_err(|e| e.to_string())?;
        if c.connect().is_err() {
            return Ok(()); // Discord isn't open
        }
        *slot = Some(c);
    }
    // the pictures: an Art Assets key from the Developer Portal ("app") or a picture's https link; the big one is the app's
    // unless the page names another (the run's Nightlord), the small one in its corner only when named (your depth)
    let art = art.unwrap_or_default();
    let large = art.large.as_deref().filter(|s| !s.is_empty()).unwrap_or("app");
    let large_text = art.large_text.as_deref().filter(|s| !s.is_empty()).unwrap_or("Nightreign Companion");
    let mut assets = activity::Assets::new().large_image(large).large_text(large_text);
    if let Some(sm) = art.small.as_deref().filter(|s| !s.is_empty()) {
        assets = assets.small_image(sm);
        if let Some(st) = art.small_text.as_deref().filter(|s| !s.is_empty()) {
            assets = assets.small_text(st);
        }
    }
    let mut a = activity::Activity::new().details(&details).assets(assets);
    if let Some(s) = state.as_deref().filter(|s| !s.is_empty()) {
        a = a.state(s);
    }
    if let Some(t) = start {
        a = a.timestamps(activity::Timestamps::new().start(t));
    }
    // how many of you of how many: Discord shows it as (2 of 3) after the second line
    if let Some(p) = party.filter(|p| p[0] >= 1 && p[1] >= p[0]) {
        a = a.party(activity::Party::new().id("nightreign").size(p));
    }
    let c = slot.as_mut().unwrap();
    if c.set_activity(a.clone()).is_err() {
        // Discord was closed and opened again: one new connection, then leave it for next time
        let _ = c.close();
        *slot = None;
        let mut n = DiscordIpcClient::new(DISCORD_APP_ID).map_err(|e| e.to_string())?;
        if n.connect().is_ok() && n.set_activity(a).is_ok() {
            *slot = Some(n);
        }
    }
    Ok(())
}

// ---- Twitch ----
// The chat bot (Settings > Twitch) signs in as you with Twitch's device code: the app shows a code, you enter it
// at twitch.tv/activate, the app gets a token for reading and writing your chat. The chat itself runs in the planner
// page (a WebSocket); these are the sign-in calls, which a page can't make to id.twitch.tv.

/// The app's Client ID on Twitch (dev.twitch.tv, a Public client): not a secret.
const TWITCH_CLIENT_ID: &str = "wpmex0pcb3j9tnoew6gbe0tslxwbc3";
const TWITCH_SCOPES: &str = "chat:read chat:edit";

/// op "device": a code to enter at twitch.tv/activate; "poll": the token once you have (pending: true until then);
/// "refresh": a new token from the refresh one; "validate": whose token it is (login). Answers Twitch's JSON.
#[tauri::command]
async fn twitch_auth(op: String, code: Option<String>, token: Option<String>) -> Result<serde_json::Value, String> {
    if TWITCH_CLIENT_ID.is_empty() {
        return Err("Twitch isn't set up in this version".into());
    }
    let id = "https://id.twitch.tv/oauth2";
    let r = match op.as_str() {
        "device" => ureq::post(&format!("{id}/device")).send_form(&[("client_id", TWITCH_CLIENT_ID), ("scopes", TWITCH_SCOPES)]),
        "poll" => ureq::post(&format!("{id}/token")).send_form(&[
            ("client_id", TWITCH_CLIENT_ID),
            ("scopes", TWITCH_SCOPES),
            ("device_code", code.as_deref().unwrap_or("")),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ]),
        "refresh" => ureq::post(&format!("{id}/token")).send_form(&[
            ("client_id", TWITCH_CLIENT_ID),
            ("grant_type", "refresh_token"),
            ("refresh_token", token.as_deref().unwrap_or("")),
        ]),
        "validate" => ureq::get(&format!("{id}/validate")).set("Authorization", &format!("OAuth {}", token.as_deref().unwrap_or(""))).call(),
        _ => return Err("unknown".into()),
    };
    match r {
        Ok(resp) => resp.into_string().map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())),
        Err(ureq::Error::Status(code, resp)) => {
            let body: serde_json::Value = resp.into_string().ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
            let msg = body.get("message").and_then(|m| m.as_str()).unwrap_or("").to_string();
            if op == "poll" && msg == "authorization_pending" {
                return Ok(serde_json::json!({ "pending": true }));
            }
            Err(format!("Twitch said {code}{}", if msg.is_empty() { String::new() } else { format!(": {msg}") }))
        }
        Err(e) => Err(format!("Couldn't reach Twitch ({e})")),
    }
}

/// Opens twitch.tv/activate (with the code filled in) in the browser.
#[tauri::command]
fn twitch_open(url: String) -> Result<(), String> {
    if !url.starts_with("https://www.twitch.tv/activate") {
        return Err("not a Twitch link".into());
    }
    #[cfg(windows)]
    // explorer with a link that has a ?query opens your Documents instead: the default browser through url.dll
    let r = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

// ---- OBS ----
// A tiny web server on this computer only (127.0.0.1), for an OBS Browser Source: / is the page (obs.html, from the
// app's own files, like the fonts and overlay-card.js it loads), /obs.json what it shows, which the planner sets.

const OBS_PORT: u16 = 48777;

/// Turns the OBS page on or off and sets what it shows (JSON from the planner). The first time it is on, starts the
/// server; answers the page's address, or why the server couldn't start (the port taken by another program).
#[tauri::command]
async fn obs_set(app: AppHandle, on: bool, json: String) -> Result<String, String> {
    {
        let st = app.state::<AppState>();
        let mut o = st.obs.lock().map_err(|e| e.to_string())?;
        if o.on != on || o.json != json {
            o.on = on;
            o.json = json;
            o.ver += 1;
        }
    }
    let url = format!("http://127.0.0.1:{OBS_PORT}/");
    if !on || app.state::<AppState>().obs_up.load(Ordering::SeqCst) {
        return Ok(url);
    }
    let l = std::net::TcpListener::bind(("127.0.0.1", OBS_PORT)).map_err(|e| format!("Port {OBS_PORT} is taken by another program ({e})"))?;
    app.state::<AppState>().obs_up.store(true, Ordering::SeqCst);
    let app2 = app.clone();
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let a = app2.clone();
            std::thread::spawn(move || obs_serve(&a, c));
        }
    });
    Ok(url)
}

fn obs_serve(app: &AppHandle, c: std::net::TcpStream) {
    obs_conn(
        c,
        || app.state::<AppState>().obs.lock().ok().map(|o| (o.on, o.ver, o.json.clone())),
        |f| app.asset_resolver().get(f.to_string()).map(|a| (a.mime_type, a.bytes)),
    );
}

/// One request to the OBS server: state() is (on, version, JSON), asset(file) one of the app's files (its type and bytes).
fn obs_conn(mut c: std::net::TcpStream, state: impl Fn() -> Option<(bool, u64, String)>, asset: impl Fn(&str) -> Option<(String, Vec<u8>)>) {
    use std::io::{Read, Write};
    let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let mut n = 0;
    while n < buf.len() {
        match c.read(&mut buf[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => {
                n += k;
                if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
        }
    }
    let head = String::from_utf8_lossy(&buf[..n]);
    let mut parts = head.lines().next().unwrap_or("").split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let reply = |c: &mut std::net::TcpStream, code: &str, mime: &str, body: &[u8]| {
        let _ = write!(c, "HTTP/1.1 {code}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = c.write_all(body);
    };
    if method != "GET" {
        return reply(&mut c, "405 Method Not Allowed", "text/plain", b"");
    }
    if path == "/obs.json" {
        let Some((on, ver, json)) = state() else { return reply(&mut c, "500 Internal Server Error", "text/plain", b"") };
        let have = query.strip_prefix("v=").and_then(|v| v.parse::<u64>().ok());
        if have == Some(ver) {
            return reply(&mut c, "204 No Content", "text/plain", b"");
        }
        let body = format!("{{\"v\":{ver},\"on\":{on},\"d\":{}}}", if on && !json.is_empty() { json.as_str() } else { "null" });
        return reply(&mut c, "200 OK", "application/json", body.as_bytes());
    }
    // the page and only the files it loads, from the app's own
    let file = match path {
        "/" | "/obs" | "/obs.html" => "obs.html",
        "/overlay-card.js" => "overlay-card.js",
        p if p.starts_with("/fonts/") && !p.contains("..") => &p[1..],
        _ => return reply(&mut c, "404 Not Found", "text/plain", b""),
    };
    match asset(file) {
        Some((mime, bytes)) => reply(&mut c, "200 OK", &mime, &bytes),
        None => reply(&mut c, "404 Not Found", "text/plain", b""),
    }
}

/// Posts a message to a Discord channel through its webhook (Channel settings > Integrations > Webhooks > Copy URL) and
/// answers the new message's id; with `edit` (a message id it posted before), changes that message instead.
// Feedback from Settings > Feedback: a bug or an idea goes to the app's own Discord channel. The webhook link comes from the
// build (the repo's NR_FEEDBACK_WEBHOOK secret), not from the source; one message a minute
static FEEDBACK_AT: AtomicU64 = AtomicU64::new(0);
// whether this build can send feedback at all (the page hides when not)
#[tauri::command]
fn feedback_ready() -> bool { !option_env!("NR_FEEDBACK_WEBHOOK").unwrap_or("").is_empty() }
#[tauri::command]
async fn feedback_send(kind: String, text: String, contact: String, details: String) -> Result<(), String> {
    let url = option_env!("NR_FEEDBACK_WEBHOOK").unwrap_or("");
    if url.is_empty() { return Err("Feedback isn't set up in this build.".into()); }
    let text: String = text.trim().chars().take(1500).collect();
    if text.is_empty() { return Err("Write something first.".into()); }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let last = FEEDBACK_AT.load(Ordering::Relaxed);
    if now < last + 60 { return Err(format!("Sent a moment ago; try again in {} s.", last + 60 - now)); }
    let bug = kind == "bug";
    let mut desc = text;
    let contact: String = contact.trim().chars().take(64).collect();
    if !contact.is_empty() { desc.push_str(&format!("\n\n**Contact:** {contact}")); }
    let details: String = details.trim().chars().take(200).collect();
    if !details.is_empty() { desc.push_str(&format!("\n**App:** {details}")); }
    let body = serde_json::json!({ "embeds": [{ "title": if bug { "Bug" } else { "Idea" }, "description": desc, "color": if bug { 0xE5534B } else { 0x5BA7E0 } }], "allowed_mentions": { "parse": [] } });
    match ureq::post(url).timeout(std::time::Duration::from_secs(15)).set("Content-Type", "application/json").send_string(&body.to_string()) {
        Ok(_) => { FEEDBACK_AT.store(now, Ordering::Relaxed); Ok(()) }
        Err(ureq::Error::Status(429, _)) => Err("Too many messages right now; try again in a minute.".into()),
        Err(ureq::Error::Status(code, _)) => Err(format!("Couldn't send (Discord answered {code}).")),
        Err(_) => Err("Couldn't reach Discord. Check the internet connection.".into()),
    }
}

#[tauri::command]
async fn discord_post(url: String, content: String, color: Option<u32>, edit: Option<String>) -> Result<Option<String>, String> {
    let ok = ["https://discord.com/api/webhooks/", "https://discordapp.com/api/webhooks/", "https://canary.discord.com/api/webhooks/", "https://ptb.discord.com/api/webhooks/"];
    if !ok.iter().any(|p| url.starts_with(p)) {
        return Err("That isn't a Discord webhook link.".into());
    }
    // with a colour: an embed, the message in its body and the colour as the strip down its left side
    let body = match color {
        Some(c) => serde_json::json!({ "embeds": [{ "description": content, "color": c }], "allowed_mentions": { "parse": [] } }),
        None => serde_json::json!({ "content": content, "allowed_mentions": { "parse": [] } }),
    };
    // the webhook link may carry a query (a thread, say): the message's own path goes before it
    let (base, query) = match url.split_once('?') { Some((b, q)) => (b.to_string(), format!("?{q}")), None => (url.clone(), String::new()) };
    let req = match edit.as_deref().filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())) {
        Some(id) => ureq::request("PATCH", &format!("{base}/messages/{id}{query}")),
        // wait=true: Discord answers with the message, so its id can be kept for an edit
        None => ureq::post(&format!("{base}{}wait=true", if query.is_empty() { "?".to_string() } else { format!("{query}&") })),
    };
    match req.timeout(std::time::Duration::from_secs(15)).set("Content-Type", "application/json").send_string(&body.to_string()) {
        Ok(res) => Ok(res.into_string().ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).and_then(|v| v.get("id").and_then(|i| i.as_str()).map(String::from))),
        Err(ureq::Error::Status(code, _)) => Err(match code {
            401 | 404 => "Discord doesn't know this webhook: it was deleted or the link is wrong.".into(),
            429 => "Discord asks to slow down; try again in a minute.".into(),
            _ => format!("Discord answered {code}."),
        }),
        Err(_) => Err("Couldn't reach Discord. Check the internet connection.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// the OBS page's server, over a real socket: the page and its files, what it shows, 204 when nothing changed
    #[test]
    fn obs_server() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let on = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
        let on2 = on.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let on3 = on2.clone();
                obs_conn(
                    c,
                    move || Some((on3.load(Ordering::SeqCst), 7, r#"{"me":{"dep":4,"rate":4330}}"#.to_string())),
                    |f| match f {
                        "obs.html" => Some(("text/html".into(), b"<!doctype html>page".to_vec())),
                        "overlay-card.js" => Some(("text/javascript".into(), b"card".to_vec())),
                        "fonts/fonts.css" => Some(("text/css".into(), b"css".to_vec())),
                        _ => None,
                    },
                );
            }
        });
        let get = |req: &str| -> (String, String) {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.write_all(req.as_bytes()).unwrap();
            let mut out = String::new();
            s.read_to_string(&mut out).unwrap();
            let (h, b) = out.split_once("\r\n\r\n").unwrap();
            (h.to_string(), b.to_string())
        };
        let g = |p: &str| get(&format!("GET {p} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"));
        let (h, b) = g("/");
        assert!(h.starts_with("HTTP/1.1 200") && h.contains("Content-Type: text/html") && h.contains("Content-Length: 19"), "{h}");
        assert_eq!(b, "<!doctype html>page");
        assert_eq!(g("/obs").1, "<!doctype html>page");
        assert!(g("/overlay-card.js").0.contains("text/javascript"));
        assert!(g("/fonts/fonts.css").0.contains("text/css"));
        let (h, b) = g("/obs.json?v=-1");
        assert!(h.starts_with("HTTP/1.1 200") && h.contains("application/json"), "{h}");
        assert_eq!(b, r#"{"v":7,"on":true,"d":{"me":{"dep":4,"rate":4330}}}"#);
        let (h, b) = g("/obs.json?v=7");
        assert!(h.starts_with("HTTP/1.1 204") && b.is_empty(), "{h}");
        assert!(g("/obs.json?v=6").0.starts_with("HTTP/1.1 200"));
        assert!(g("/nope").0.starts_with("HTTP/1.1 404"));
        assert!(g("/fonts/../secret").0.starts_with("HTTP/1.1 404"));
        assert!(g("/fonts/missing.woff2").0.starts_with("HTTP/1.1 404"));
        assert!(get("POST / HTTP/1.1\r\nContent-Length: 0\r\n\r\n").0.starts_with("HTTP/1.1 405"));
        on.store(false, Ordering::SeqCst);
        assert_eq!(g("/obs.json?v=-1").1, r#"{"v":7,"on":false,"d":null}"#);
    }

    #[test]
    fn backup_names_and_limit() {
        assert_eq!(stamp_name(0.0, 0), "1970-01-01 00-00-00");
        assert_eq!(stamp_name(1_795_994_497_000.0, 60), "2026-11-30 00-21-37");
        assert_eq!(stamp_name(951_782_400_000.0, 0), "2000-02-29 00-00-00");
        let tmp = std::env::temp_dir().join(format!("nrp-bk-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let mut idx = BTreeMap::new();
        for i in 0..5 {
            let n = format!("b{}.sl2", i);
            fs::write(tmp.join(&n), b"x").unwrap();
            idx.insert(n, BackupMeta { at: i as f64, pinned: i == 0, ..Default::default() });
        }
        prune(&tmp, &mut idx, 2, 0);
        let mut left: Vec<_> = idx.keys().cloned().collect();
        left.sort();
        assert_eq!(left, vec!["b0.sl2", "b3.sl2", "b4.sl2"], "the two newest stay, and the pinned one");
        assert!(!tmp.join("b1.sl2").exists());
        assert_eq!(pin_folder("2026.12.03_10-55_manual", true), "2026.12.03_10-55_manual_pinned");
        assert_eq!(pin_folder("2026.12.03_10-55_manual_2_pinned", false), "2026.12.03_10-55_manual_2");
        assert_eq!(pin_folder("2026.12.03_10-55_run_pinned", true), "2026.12.03_10-55_run_pinned");
        assert_eq!((bk_kind("NR0000.sl2"), bk_kind("NR0000.co2"), bk_kind("NR0000.DB2")), ("Vanilla", "Seamless", "Daybreak"));
        // hand-made copies have their own limit (0 = all stay), automatic ones theirs
        let mut km = BTreeMap::new();
        for i in 0..4 {
            let n = format!("m{}.sl2", i);
            fs::write(tmp.join(&n), b"x").unwrap();
            km.insert(n, BackupMeta { at: i as f64, reason: if i % 2 == 0 { "manual".into() } else { "run".into() }, ..Default::default() });
        }
        let mut a = km.clone();
        prune(&tmp, &mut a, 1, 0);
        assert_eq!(a.keys().cloned().collect::<Vec<_>>(), vec!["m0.sl2", "m2.sl2", "m3.sl2"]);
        for i in 0..4 { fs::write(tmp.join(format!("m{}.sl2", i)), b"x").unwrap(); }
        let mut b = km.clone();
        prune(&tmp, &mut b, 1, 1);
        assert_eq!(b.keys().cloned().collect::<Vec<_>>(), vec!["m2.sl2", "m3.sl2"]);
        // each save its own limit
        let mut two = BTreeMap::new();
        for i in 0..4 {
            let n = format!("s{}.sl2", i);
            fs::write(tmp.join(&n), b"x").unwrap();
            two.insert(n, BackupMeta { at: i as f64, reason: "run".into(), src: if i < 2 { "NR0000.sl2".into() } else { "NR0000.db2".into() }, ..Default::default() });
        }
        prune(&tmp, &mut two, 1, 0);
        assert_eq!(two.keys().cloned().collect::<Vec<_>>(), vec!["s1.sl2", "s3.sl2"]);
        let _ = fs::remove_dir_all(&tmp);
        // copies live in folders under the save's own name, in their game's folder (Vanilla, Seamless, Daybreak); an old flat copy moves into one; pruning drops the folder
        let tmp = std::env::temp_dir().join(format!("nrp-bkf-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        fs::write(tmp.join("NR0000 2026-12-01 03-26-05 manual.sl2"), b"old").unwrap();
        let mut idx = BTreeMap::new();
        idx.insert("NR0000 2026-12-01 03-26-05 manual.sl2".to_string(), BackupMeta { src: "C:/x/NR0000.sl2".into(), reason: "manual".into(), at: 1.0, ..Default::default() });
        save_index(&tmp, &idx);
        let idx = load_index(&tmp);
        assert_eq!(idx.keys().cloned().collect::<Vec<_>>(), vec!["Vanilla/2026.12.01_03-26_manual/NR0000.sl2"]);
        assert_eq!(fs::read(tmp.join("Vanilla").join("2026.12.01_03-26_manual").join("NR0000.sl2")).unwrap(), b"old");
        assert_eq!(folder_name("2026-12-03 10-55-12", "tray"), "2026.12.03_10-55_manual");
        assert_eq!(folder_name("2026-12-03 10-55-12", "win"), "2026.12.03_10-55_win");
        assert_eq!(bk_folder(&tmp.join("Vanilla"), "2026.12.01_03-26_manual"), "2026.12.01_03-26_manual_2");
        // a 0.88.0 folder ("2026-12-02 09-15-30") gets the new name too
        fs::create_dir_all(tmp.join("2026-12-02 09-15-30")).unwrap();
        fs::write(tmp.join("2026-12-02 09-15-30").join("NR0000.sl2"), b"mid").unwrap();
        let mut i2 = load_index(&tmp);
        i2.insert("2026-12-02 09-15-30/NR0000.sl2".into(), BackupMeta { src: "C:/x/NR0000.sl2".into(), reason: "win".into(), at: 0.5, ..Default::default() });
        save_index(&tmp, &i2);
        let i2 = load_index(&tmp);
        assert!(i2.contains_key("Vanilla/2026.12.02_09-15_win/NR0000.sl2") && !tmp.join("2026-12-02 09-15-30").exists());
        let mut i2 = i2;
        i2.remove("Vanilla/2026.12.02_09-15_win/NR0000.sl2");
        let _ = fs::remove_dir_all(tmp.join("Vanilla").join("2026.12.02_09-15_win"));
        save_index(&tmp, &i2);
        fs::create_dir_all(tmp.join("02.12.2026_08-00_run")).unwrap();
        fs::write(tmp.join("02.12.2026_08-00_run").join("NR0000.sl2"), b"u").unwrap();
        let mut i3 = load_index(&tmp);
        i3.insert("02.12.2026_08-00_run/NR0000.sl2".into(), BackupMeta { src: "C:/x/NR0000.sl2".into(), reason: "run".into(), at: 0.4, ..Default::default() });
        save_index(&tmp, &i3);
        let mut i3 = load_index(&tmp);
        assert!(i3.contains_key("Vanilla/2026.12.02_08-00_run/NR0000.sl2") && !tmp.join("02.12.2026_08-00_run").exists());
        i3.remove("Vanilla/2026.12.02_08-00_run/NR0000.sl2");
        let _ = fs::remove_dir_all(tmp.join("Vanilla").join("2026.12.02_08-00_run"));
        save_index(&tmp, &i3);
        fs::create_dir_all(tmp.join("02.12.2026 07-30 close")).unwrap();
        fs::write(tmp.join("02.12.2026 07-30 close").join("NR0000.sl2"), b"d").unwrap();
        let mut i4 = load_index(&tmp);
        i4.insert("02.12.2026 07-30 close/NR0000.sl2".into(), BackupMeta { src: "C:/x/NR0000.sl2".into(), reason: "close".into(), at: 0.3, ..Default::default() });
        save_index(&tmp, &i4);
        let mut i4 = load_index(&tmp);
        assert!(i4.contains_key("Vanilla/2026.12.02_07-30_close/NR0000.sl2"), "{:?}", i4.keys().collect::<Vec<_>>());
        i4.remove("Vanilla/2026.12.02_07-30_close/NR0000.sl2");
        let _ = fs::remove_dir_all(tmp.join("Vanilla").join("2026.12.02_07-30_close"));
        save_index(&tmp, &i4);
        // a folder from up to 0.106 (spaces) gets underscores
        fs::create_dir_all(tmp.join("2026.12.03 10-55 manual (2) pinned")).unwrap();
        fs::write(tmp.join("2026.12.03 10-55 manual (2) pinned").join("NR0000.sl2"), b"s").unwrap();
        let mut i5 = load_index(&tmp);
        i5.insert("2026.12.03 10-55 manual (2) pinned/NR0000.sl2".into(), BackupMeta { src: "C:/x/NR0000.sl2".into(), reason: "manual".into(), at: 0.2, pinned: true, ..Default::default() });
        save_index(&tmp, &i5);
        let mut i5 = load_index(&tmp);
        assert!(i5.contains_key("Vanilla/2026.12.03_10-55_manual_2_pinned/NR0000.sl2") && !tmp.join("2026.12.03 10-55 manual (2) pinned").exists(), "{:?}", i5.keys().collect::<Vec<_>>());
        i5.remove("Vanilla/2026.12.03_10-55_manual_2_pinned/NR0000.sl2");
        let _ = fs::remove_dir_all(tmp.join("Vanilla").join("2026.12.03_10-55_manual_2_pinned"));
        save_index(&tmp, &i5);
        // a Daybreak copy from before 0.114.61 goes to the Daybreak folder
        fs::create_dir_all(tmp.join("2026.12.05_10-00_run")).unwrap();
        fs::write(tmp.join("2026.12.05_10-00_run").join("NR0000.db2"), b"db").unwrap();
        let mut i6 = load_index(&tmp);
        i6.insert("2026.12.05_10-00_run/NR0000.db2".into(), BackupMeta { src: "C:/x/NR0000.db2".into(), reason: "run".into(), at: 0.1, ..Default::default() });
        save_index(&tmp, &i6);
        let mut i6 = load_index(&tmp);
        assert_eq!(fs::read(tmp.join("Daybreak").join("2026.12.05_10-00_run").join("NR0000.db2")).unwrap(), b"db", "{:?}", i6.keys().collect::<Vec<_>>());
        i6.remove("Daybreak/2026.12.05_10-00_run/NR0000.db2").expect("keyed in its folder");
        let _ = fs::remove_dir_all(tmp.join("Daybreak"));
        save_index(&tmp, &i6);
        let mut idx = load_index(&tmp);
        prune(&tmp, &mut idx, 0, 0);
        assert_eq!(idx.len(), 1, "0 keeps everything");
        idx.get_mut("Vanilla/2026.12.01_03-26_manual/NR0000.sl2").unwrap().at = 1.0;
        let mut more = idx.clone();
        fs::create_dir_all(tmp.join("b")).unwrap();
        fs::write(tmp.join("b").join("NR0000.sl2"), b"new").unwrap();
        let src = more["Vanilla/2026.12.01_03-26_manual/NR0000.sl2"].src.clone();   // the same save: the limit is per save
        more.insert("b/NR0000.sl2".into(), BackupMeta { at: 2.0, reason: "manual".into(), src, ..Default::default() });
        prune(&tmp, &mut more, 0, 1);
        assert!(!tmp.join("Vanilla").join("2026.12.01_03-26_manual").exists(), "the pruned copy's folder goes too");
        assert!(tmp.join("b").join("NR0000.sl2").exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn save_names() {
        assert!(is_save_name("NR0000.sl2"));
        assert!(is_save_name("NR0000.co2"));
        assert!(is_save_name("NR0000.db2"));
        assert!(is_save_name("nr0001.SL2"));
        assert!(!is_save_name("NR0000.sl2.bak"));
        assert!(!is_save_name("NRBossArenaProgression.sl2"));
        assert!(!is_save_name("steam_autocloud.vdf"));
    }

    #[test]
    fn finds_and_guards_saves() {
        let tmp = std::env::temp_dir().join(format!("nrp-test-{}", std::process::id()));
        let dir = tmp.join("Nightreign").join("76561190000000000");
        fs::create_dir_all(&dir).unwrap();
        for f in ["NR0000.sl2", "NR0000.co2", "NR0000.sl2.bak", "NRBossArenaProgression.sl2"] {
            fs::write(dir.join(f), b"x").unwrap();
        }
        let outside = tmp.join("other.sl2");
        fs::write(&outside, b"x").unwrap();
        std::env::set_var("APPDATA", &tmp);
        let state = AppState::default();
        assert!(readable(&dir.join("NR0000.co2"), &state));
        assert!(!readable(&outside, &state), "files outside the save folder need to be picked first");
        assert!(!readable(&dir.join("..").join("..").join("other.sl2"), &state));
        state.picked.lock().unwrap().push(outside.clone());
        assert!(readable(&outside, &state));
        let _ = fs::remove_dir_all(&tmp);
    }
}
