// Desktop app bridge: gives the planner page window.nrApp on top of Tauri's IPC.
// Loaded before the page script, so the page sees it on its first run.
(function () {
  const T = window.__TAURI__;
  if (!T) return;
  const { invoke } = T.core;
  const { listen } = T.event;
  window.nrApp = {
    listSaves: () => invoke('list_saves'),
    readSave: async (path) => new Uint8Array(await invoke('read_save', { path })),
    pickSave: () => invoke('pick_save'),
    watchSave: (path) => invoke('watch_save', { path }),
    onSaveChanged: (cb) => {
      let stop = null;
      listen('saves:changed', (e) => cb(e.payload)).then((f) => { stop = f; });
      return () => { if (stop) stop(); };
    },
    version: () => T.app.getVersion(),
    // Settings > Window: whether the close button (close) and minimizing (min) hide the planner in the tray
    tray: (close, min) => invoke('app_tray', { close: !!close, min: !!min }),
    // Settings > Data: all the page keeps, saved to a file the player picks, and read back from one
    dataFile: {
      save: (json, name) => invoke('data_export', { json, name }),
      open: () => invoke('data_import'),
    },
    // Settings > Window: start with Windows, and whether it then stays in the tray; the tray menu can flip the first
    autostart: {
      get: () => invoke('autostart_get'),
      set: (on, tray) => invoke('autostart_set', { on: !!on, tray: !!tray }),
      onChange: (cb) => { listen('autostart:changed', (e) => cb(e.payload || {})); },
    },
    // the latest release page on GitHub, in the default browser (the address is fixed in the app)
    openReleases: () => invoke('open_releases'),
    // updates: the installed app downloads, verifies and installs a new version itself; the portable exe can't
    installed: () => invoke('app_installed'),
    updateCheck: () => invoke('update_check'),
    gameRunning: () => invoke('game_running'),
    updateInstall: (version) => invoke('update_install', { version: version || null }),
    onUpdateProgress: (cb) => {
      let stop = null;
      listen('update:progress', (e) => cb(e.payload)).then((f) => { stop = f; });
      return () => { if (stop) stop(); };
    },
    // Discord: the status line through the Discord app on this computer, and posting to a channel's webhook
    // Settings > OBS: the page at 127.0.0.1 (on or off, what it shows); answers its address
    // Settings > Twitch: signing in (device code) and opening twitch.tv/activate; the chat is a WebSocket in the page
    twitch: { auth: (op, code, token) => invoke('twitch_auth', { op, code: code ?? null, token: token ?? null }), open: (url) => invoke('twitch_open', { url }) },
    obs: { set: (on, json) => invoke('obs_set', { on: !!on, json: json || '' }) },
    discord: {
      presence: (details, state, start, party, art) => invoke('discord_presence', { details: details ?? null, state: state ?? null, start: start ?? null, party: party ?? null, art: art ?? null }),
      post: (url, content, color, edit) => invoke('discord_post', { url, content, color: color ?? null, edit: edit || null }),
      feedback: (kind, text, contact, details) => invoke('feedback_send', { kind, text, contact, details }),
      feedbackReady: () => invoke('feedback_ready'),
    },
    // backups of the save in the app's folder (the save itself is only read); restoring one is left to the player
    backup: {
      config: (path, label, onClose, max, tzMin, maxManual) => invoke('backup_config', { path, label, onClose: !!onClose, max, tzMin, maxManual: maxManual || 0 }),
      now: (path, reason, label, max, tzMin, maxManual) => invoke('backup_now', { path, reason, label, max, tzMin, maxManual: maxManual || 0 }),
      list: () => invoke('backup_list'),
      pin: (name, pinned) => invoke('backup_pin', { name, pinned: !!pinned }),
      prune: (max, maxManual) => invoke('backup_prune', { max, maxManual: maxManual || 0 }),
      state: (path) => invoke('backup_state', { path }),
      open: (file) => invoke('open_backups', { file: file || null }),   // the save's own folder in it
      reveal: (name) => invoke('backup_reveal', { name }),   // the backups folder with this one picked out
      onDone: (cb) => { listen('backup:done', (e) => cb(e.payload)); },
      read: async (name) => new Uint8Array(await invoke('backup_read', { name })),
    },
    // the overlay: a click-through window on top of the game with this run's Nightlord and the Dreglord cycle timer
    overlay: {
      show: (x, y, px, py) => invoke('overlay_show', { x: x ?? null, y: y ?? null, px: px ?? null, py: py ?? null }),
      hide: () => invoke('overlay_hide'),
      lock: (locked) => invoke('overlay_lock', { locked }),
      hotkey: (key) => invoke('overlay_hotkey', { key }),
      toggleKey: (key) => invoke('overlay_toggle_key', { key }),   // the key that shows or hides the overlay
      dayKey: (key) => invoke('overlay_day_key', { key }),   // the day timer's key ('' = off)
      stopKey: (key) => invoke('overlay_stop_key', { key }),   // the key that stops the Dreglord timer ('' = off)
      onToggle: (cb) => { listen('overlay:toggle', () => cb()); },
      // the overlay window finished loading: events sent before that (the card's size, look, the run) never reached it
      onReady: (cb) => { listen('overlay:ready', () => cb()); },
      // pinned after Move: where its blocks ended up, { px, py } (the screen's own pixels) and lay ({nl: [x, y], ...})
      onPlaced: (cb) => { listen('overlay:placed', (e) => cb(e.payload || {})); },
      // Pin pressed on the overlay itself (while moving, the overlay covers the screen and the planner's Pin with it)
      onPinMe: (cb) => { listen('overlay:pinme', () => cb()); },
      config: (cfg) => T.event.emit('overlay:config', cfg),
      run: (run) => T.event.emit('overlay:run', run),
      example: (run) => T.event.emit('overlay:example', run),
      daySync: (d) => T.event.emit('overlay:daysync', d),   // the day as the save has it   // what the card shows while you move it with no run going on
      // the overlay's timer: when its cycle started (wall clock, ms) or null when it isn't running; askTimer has it say now
      onTimer: (cb) => { listen('overlay:timer', (e) => cb(e.payload || {})); },
      askTimer: () => T.event.emit('overlay:timer?', null),
      test: () => T.event.emit('overlay:restart'),
      stop: () => T.event.emit('overlay:stop'),
    },
    // the map overlay: a click-through window over the game's map with this run's bosses and castle
    map: {
      show: (p) => invoke('map_show', { px: p?.px ?? null, py: p?.py ?? null, w: p?.w ?? null, h: p?.h ?? null }),
      hide: () => invoke('map_hide'),
      lock: (locked) => invoke('map_lock', { locked }),   // returns { px, py, w, h }: where it is now
      key: (key) => invoke('map_key', { key }),   // the show/hide key ('' = off)
      onToggle: (cb) => { listen('map:toggle', () => cb()); },
      onReady: (cb) => { listen('map:ready', () => cb()); },
      // pin (or the cross) pressed on the map itself while moving it
      onPinMe: (cb) => { listen('map:pinme', () => cb()); },
      data: (d) => T.event.emit('map:data', d),   // { seed, show }
    },
  };

  // The page's data in a file (data.json in the app's folder) as well as the WebView's storage: every change is written
  // there a moment later, and at start, if the file is newer than what the WebView has (its storage was wiped, say), the
  // file's copy is put back and the page reloads once.
  const AT = 'nrp.data.at', mine = (k) => /^(nrp|nr-)/.test(k) && k !== AT;
  const ls = window.localStorage, set0 = Storage.prototype.setItem, del0 = Storage.prototype.removeItem;
  let timer = null, ready = false;
  const flush = () => {
    timer = null;
    const keys = {};
    for (let i = 0; i < ls.length; i++) { const k = ls.key(i); if (mine(k)) keys[k] = ls.getItem(k); }
    const at = Date.now();
    try { set0.call(ls, AT, String(at)); } catch (e) {}
    invoke('data_save', { json: JSON.stringify({ v: 1, at, keys }) }).catch(() => {});
  };
  const soon = () => { if (ready && !timer) timer = setTimeout(flush, 800); };
  Storage.prototype.setItem = function (k, v) { set0.call(this, k, v); if (this === ls && mine(String(k))) soon(); };
  Storage.prototype.removeItem = function (k) { del0.call(this, k); if (this === ls && mine(String(k))) soon(); };
  window.addEventListener('pagehide', () => { if (timer) { clearTimeout(timer); flush(); } });
  invoke('data_load').then((txt) => {
    let f = null; try { f = txt ? JSON.parse(txt) : null; } catch (e) {}
    const localAt = +(ls.getItem(AT) || 0);
    let hasLocal = false; for (let i = 0; i < ls.length; i++) if (mine(ls.key(i))) { hasLocal = true; break; }
    if (f && f.keys && f.at > localAt && (!hasLocal || !localAt) && !sessionStorage.getItem('nrp.restored')) {
      // the WebView lost its storage: put the file's copy back and start over with it
      for (const [k, v] of Object.entries(f.keys)) { try { set0.call(ls, k, v); } catch (e) {} }
      try { set0.call(ls, AT, String(f.at)); sessionStorage.setItem('nrp.restored', '1'); } catch (e) {}
      location.reload(); return;
    }
    ready = true;
    if (!f || localAt > (f.at || 0) || !localAt) flush();   // no file yet, or the WebView has newer: write it now
  }).catch(() => { ready = true; });
})();
