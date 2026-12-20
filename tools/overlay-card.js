// The overlay card: what it shows and how it looks. Shared by the overlay window (tools/overlay.html) and the
// live preview in the planner's Settings, so the two can't drift apart. Every class starts with "oc".
//
// render(cfg, run, t, moving, day) -> { html, cls, empty, state, bga }
//   cfg: the overlay settings (timer, simple, showTime, showZone, showBar, barH, mk, zones, cycle, key, nl, nlName, bg)
//   run: this run's Nightlord as the planner sends it ({name, title, don, ev, weak: {dmg, st}}) or null
//   t:   seconds into the Dreglord cycle, or null before the first press
//   day: the day timer, {s: seconds since the day's title showed, n: 1 or 2}, or null before the first press
(function (g) {
  const CSS = `
.oc{--oc-fg:#DDE3EC;--oc-muted:#8E9AB0;--oc-accent:#AFC3E3;--oc-good:#6CC48C;--oc-mid:#E8C04A;--oc-bad:#E2685A;--oc-ev:#B48AE8;--oc-night:var(--oc-ev);--oc-line:rgba(175,195,227,.22);
  font-family:"EB Garamond",Garamond,"Times New Roman",serif;font-size-adjust:.47;font-variant-numeric:lining-nums tabular-nums;font-size:14px;line-height:normal;text-align:left;color:var(--oc-fg);
  border-radius:0;background:rgba(9,14,24,var(--oc-bga,.7));text-shadow:0 1px 3px rgba(0,0,0,calc((1 - var(--oc-bga,.7)) * .9));border:1px solid var(--oc-line);padding:10px 14px;display:flex;flex-direction:column;gap:10px;box-sizing:border-box}
.oc[hidden]{display:none}
/* the overlay as separate blocks (the Nightlord, the day timer, the Dreglord timer), each its own card, placed in a layout */
.oc-lay{position:relative}
.oc-lay > .oc{position:absolute;width:284px}
.oc-lay > .oc.oc-grab{cursor:grab} .oc-lay > .oc.oc-grabbing{cursor:grabbing}
/* Frame off: no line round a block (a timer's zone colour still frames it, that is the timer's signal) */
.oc.oc-nofr:not(.oc-alert):not(.oc-calm):not(.oc-move):not(.oc-tide){border-color:transparent}
.oc *{box-sizing:border-box}
.oc-sec{display:flex;flex-direction:column;gap:8px}
.oc-sec + .oc-sec{border-top:1px solid var(--oc-line);padding-top:10px}
.oc-nl{gap:7px}
.oc-name{font-family:"EB Garamond",Georgia,serif;font-size:23px;font-weight:600;line-height:1.1}
.oc-name .oc-ev{color:var(--oc-ev)}
.oc-id{display:flex;flex-direction:column;gap:1px;min-width:0}
/* the Nightlord's medallion behind its part of the card, at the right: bigger than it, top and bottom cut off, fading
   out to the left so the name stays clear */
.oc-nl{position:relative;isolation:isolate}
.oc-nlbg{position:absolute;z-index:-1;right:-14px;top:-10px;bottom:-8px;width:170px;overflow:hidden;pointer-events:none;-webkit-mask-image:linear-gradient(270deg,#000 35%,transparent 95%);mask-image:linear-gradient(270deg,#000 35%,transparent 95%);opacity:.5}
.oc-nlbg img{position:absolute;right:-6px;top:50%;width:160px;height:160px;transform:translateY(-50%)}
.oc-sub{font-size:12px;color:var(--oc-muted)}
/* what the Nightlord is weak to, one row under the name: damage types | statuses, as the game's icons */
.oc-weak{display:flex;flex-wrap:wrap;align-items:flex-start;gap:4px}
.oc-sep{flex:none;width:1px;height:20px;margin:3px 5px 0;background:var(--oc-line)}
.oc-tag{display:flex;flex-direction:column;align-items:center;gap:3px;flex:none;color:var(--c)}
.oc-tag svg{width:26px;height:26px;fill:currentColor}
/* the icon zoomed past the game's own bevel, so the symbol fills the tile */
.oc-tag b{display:block;width:26px;height:26px;border-radius:4px;overflow:hidden;box-shadow:0 0 0 1px rgba(0,0,0,.5)}
.oc-tag b img{width:100%;height:100%;display:block;transform:scale(1.22)}
/* how easily a status builds up on it: a green bar under it if easily, yellow if slower, red if very slowly */
.oc-lv1::after,.oc-lv2::after,.oc-lv3::after{content:"";align-self:stretch;height:3px;margin:0 3px;border-radius:2px}
.oc-lv1::after{background:var(--oc-good)}
.oc-lv2::after{background:var(--oc-mid)}
.oc-lv3::after{background:var(--oc-bad)}
.oc-none{font-size:12px;color:var(--oc-muted)}
/* the day timer: one line (which day, the next event and how long until it) over a thin bar of the 14 minutes */
.oc-day{gap:6px}
.oc-dl{display:flex;align-items:baseline;gap:10px;font-size:14px;white-space:nowrap}
.oc-dn{font-size:13px;color:var(--oc-muted)}
.oc-idle .oc-dt{margin-left:auto;color:var(--oc-muted);white-space:normal;min-width:0;text-align:right}   /* a long hotkey name wraps instead of running out of the card */
.oc-dlab{margin-left:auto;font-size:14px;color:var(--oc-muted)}
.oc-dbig{font-family:"EB Garamond",Garamond,serif;font-size:20px;font-weight:600;line-height:1.1;font-variant-numeric:tabular-nums;color:var(--oc-fg)}
.oc-dword{margin-left:auto;font-size:17px}
.oc-dhot .oc-dbig{color:var(--oc-night)}
.oc-dtw{position:relative;padding:3px 0}
.oc-dtrack{position:relative;height:9px;border-radius:2px;background:rgba(175,195,227,.14);overflow:hidden}
.oc-dtrack i{position:absolute;top:0;bottom:0;background:var(--oc-night);opacity:.8;box-shadow:inset 1px 0 0 rgba(0,0,0,.5),inset -1px 0 0 rgba(0,0,0,.5)}
.oc-dtrack s{position:absolute;left:0;top:0;bottom:0;background:rgba(6,9,16,.55)}
.oc-dtw b{position:absolute;top:0;bottom:0;width:3px;margin-left:-1.5px;background:var(--mkc,#fff);border-radius:1px;box-shadow:0 0 0 1px rgba(0,0,0,.7)}
.oc-dticks{position:relative;height:12px;font-size:11px;line-height:12px;color:var(--oc-muted)}
.oc-dticks span{position:absolute;transform:translateX(-50%)} .oc-dticks span:last-child{transform:translateX(-100%)}
.oc-wait{visibility:hidden}
/* a timer keeps one height whether it waits or runs: the line it shows and the one it doesn't share one cell, the
   other one invisible, so the card (and the overlay window) never changes size when a timer starts or stops */
.oc-stack{display:grid} .oc-stack > *{grid-area:1 / 1;min-width:0} .oc-stack > .oc-sec{padding:0;border:0}
.oc-main{display:flex;align-items:baseline;gap:8px}
.oc-big{font-family:"EB Garamond",Garamond,serif;font-size:38px;font-weight:600;line-height:1.1;font-variant-numeric:tabular-nums}
.oc-big small{font-size:16px;color:var(--oc-muted);margin-left:2px}
.oc-zl{margin-left:auto;font-size:13px;font-weight:600;letter-spacing:.04em;text-transform:uppercase}
.oc-zbig{font-size:26px;font-weight:600;letter-spacing:.04em;text-transform:uppercase;line-height:38px}
.oc-hint{font-size:13px;color:var(--oc-muted)}
/* the cycle bar: flat blocks with a dark seam at each zone edge, the passed part dimmed, a playhead standing out */
.oc-trackw{position:relative;padding:4px 0}
.oc-track{position:relative;height:8px;border-radius:2px;background:rgba(255,255,255,.12);overflow:hidden}
.oc-track i{position:absolute;top:0;bottom:0;box-shadow:inset 1px 0 0 rgba(0,0,0,.55),inset -1px 0 0 rgba(0,0,0,.55)}
.oc-track i.oc-g{background:#4FAF72} .oc-track i.oc-r{background:#D2483A}
.oc-track s{position:absolute;top:0;bottom:0;left:0;background:rgba(6,9,16,.5);text-decoration:none}
.oc-trackw b{position:absolute;top:0;bottom:0;width:var(--mk,3px);margin-left:calc(var(--mk,3px) / -2);background:var(--mkc,#fff);border-radius:1px;box-shadow:0 0 0 1px rgba(0,0,0,.7)}
.oc-tm.oc-safe .oc-big,.oc-tm.oc-safe .oc-zl,.oc-tm.oc-safe .oc-zbig{color:var(--oc-good)}
.oc-tm.oc-danger .oc-big,.oc-tm.oc-danger .oc-zl,.oc-tm.oc-danger .oc-zbig{color:var(--oc-bad)}
/* the frame takes the zone's colour, thick enough to read without the bar; drawn inside, so nothing moves */
.oc.oc-alert{border-color:var(--oc-bad);box-shadow:inset 0 0 0 2px var(--oc-bad)}
.oc.oc-tide{border-color:var(--oc-bad);box-shadow:inset 0 0 0 2px var(--oc-bad)}
.oc-tidez .oc-dtrack i{background:var(--oc-bad);opacity:.9}
.oc-lay > .oc.oc-tq{width:auto;padding:0;border:0;background:none;box-shadow:none} .oc-tsq{width:40px;height:40px;background:var(--oc-bad);box-shadow:0 0 0 1px rgba(0,0,0,.6)}
.oc.oc-calm{border-color:var(--oc-good);box-shadow:inset 0 0 0 2px var(--oc-good)}
.oc.oc-move{border:1px dashed var(--oc-accent);cursor:move}
/* simple mode with nothing else on the card: a square filled with the zone's colour, out to the card's edges */
.oc-sbox{width:48px;height:48px;margin:-10px -14px;background:var(--oc-muted)}
.oc-sbox.oc-safe{background:var(--oc-good)} .oc-sbox.oc-danger{background:var(--oc-bad)}
/* the OBS page (Settings > Stream): one row, your rating, this run's Nightlord, today's runs */
.oc.ob{flex-direction:row;align-items:center;gap:0;padding:8px 4px;width:max-content}
/* sizes on a 4px grid: 8px between an icon and its text, 8px either side of a divider, the depth badge 56px, the medallion 48px */
.ob-s{display:flex;align-items:center;gap:8px;padding:0 8px;min-height:48px}
.ob-s + .ob-s{border-left:1px solid var(--oc-line)}
.ob-t{display:flex;flex-direction:column;gap:0;white-space:nowrap}
.ob-k{font-size:18px;line-height:20px;color:var(--oc-muted);letter-spacing:.02em} .ob-k b{font-weight:600}
.ob-v{font-size:28px;font-weight:600;line-height:32px}
.ob-v .oc-ev{color:var(--oc-ev)} .ob-g{color:var(--oc-good)} .ob-b{color:var(--oc-bad)} .ob-m{color:var(--oc-muted);font-weight:500}
.ob-dep{width:56px;height:56px;flex:none;object-fit:contain;margin:14px 0 -14px}
/* the badge's diamond with its number is in the picture's top quarter: the badge sits 14px low so the diamond is level
   with the rating, and the row has the room for it below */
.oc.ob.ob-wd{padding-bottom:22px}
.ob-nl{position:relative;width:48px;height:48px;flex:none}
.ob-nl > img,.ob-nl > svg{width:48px;height:48px;object-fit:contain;display:block}
.ob-nl .ob-sd{position:absolute;right:-4px;bottom:-4px;width:24px;height:24px}
/* the rating and Today keep one width, whatever their numbers (the rating goes up to 9,999; ▼ −8,888) */
.ob-rate .ob-t{min-width:76px} .ob-day .ob-t{min-width:148px}
`;
  // "Ctrl+Shift+KeyO" as people say it: Ctrl + Shift + O
  const keyName = k => String(k || '').split('+').filter(Boolean).map(t => t === 'Super' ? 'Win' : t.replace(/^Key(?=[A-Z]$)/, '').replace(/^Digit(?=\d$)/, '').replace(/^Numpad/, 'Num ').replace(/^Arrow/, '')).join(' + ');
  const esc = s => String(s == null ? '' : s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

  // Our own icons for each damage type and status, drawn for the planner on a 24-unit grid in the type's colour.
  // They use the symbols the game uses for each one, not its art: weapons for the physical types, a glintstone
  // sparkle for magic, a halo for holy, a scarlet bloom for rot, a closed eye for sleep, a flame-crowned eye for madness.
  const ICON = {
    Physical: "<path d=\"M22 2 21.6 5.4 10.9 15.5 8.5 13.1 18.6 2.4Z M4.88 11.32 12.68 19.12 14.52 17.28 6.72 9.48Z M8.88 13.49 6.34 16.04 7.96 17.66 10.51 15.12Z M4.79 17.41a1.8 1.8 0 1 0 3.6 0a1.8 1.8 0 1 0 -3.6 0Z\"/>",
    Strike: "<path d=\"M22.26 11.07 17.87 15.46 8.54 6.13 12.93 1.74Z M12.71 9.45 2.18 19.98 4.02 21.82 14.55 11.29Z\"/>",
    Slash: "<path d=\"M22.4 1.6C20.6 9.6 14.6 15.6 8.6 18.4L5.6 15.4C12 12.4 17.4 8 22.4 1.6Z M2.68 14.72 9.08 21.12 10.92 19.28 4.52 12.88Z M5.79 16.79 2.19 20.39 3.81 22.01 7.41 18.41Z M1 21.6a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0 -3.2 0Z\"/>",
    Pierce: "<path d=\"M22.4 1.6 20 9.4 14.6 10.6 13.4 10.2 13.8 9.4 14.6 4Z M13.72 8.52 1.32 20.92 3.08 22.68 15.48 10.28Z\"/>",
    Magic: "<path d=\"M10 1.5C11.44 9.06 11.44 9.06 19 10.5C11.44 11.94 11.44 11.94 10 19.5C8.56 11.94 8.56 11.94 1 10.5C8.56 9.06 8.56 9.06 10 1.5Z M19 15C19.64 18.36 19.64 18.36 23 19C19.64 19.64 19.64 19.64 19 23C18.36 19.64 18.36 19.64 15 19C18.36 18.36 18.36 18.36 19 15Z M19.4 1.6C19.88 3.52 19.88 3.52 21.8 4C19.88 4.48 19.88 4.48 19.4 6.4C18.92 4.48 18.92 4.48 17 4C18.92 3.52 18.92 3.52 19.4 1.6Z\"/>",
    Fire: "<path fill-rule=\"evenodd\" d=\"M12.6 1.2C13.4 5.6 20 8.6 20 15A8 8 0 0 1 4 15C4 11.4 6 8.8 8 7.4 8 9.8 8.8 11.4 10.4 12.2 9.6 8.2 10.6 4.4 12.6 1.2ZM12.4 13.2C13.6 15.4 16 16.6 16 19A4 4 0 0 1 8 19C8 17.4 8.9 16.2 9.9 15.6 10.3 16.7 10.9 17.3 11.6 17.5 11.3 15.8 11.6 14.4 12.4 13.2Z\"/>",
    Lightning: "<path d=\"M13.4 1 3.8 13.8H11L8.8 23 20.2 9.6H13L15.8 1Z\"/>",
    Holy: "<path fill-rule=\"evenodd\" d=\"M6.6 12a5.4 5.4 0 1 0 10.8 0a5.4 5.4 0 1 0 -10.8 0ZM8.8 12a3.2 3.2 0 1 0 6.4 0a3.2 3.2 0 1 0 -6.4 0Z\"/><path d=\"M12 4.4L12 0.6M17.37 6.63L18.79 5.21M19.6 12L23.4 12M17.37 17.37L18.79 18.79M12 19.6L12 23.4M6.63 17.37L5.21 18.79M4.4 12L0.6 12M6.63 6.63L5.21 5.21\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
    Poison: "<path fill-rule=\"evenodd\" d=\"M8.2 1.4H15.8V3.8H14.6V8.4A7.4 7.4 0 1 1 9.4 8.4V3.8H8.2ZM7.5 16.6a1.9 1.9 0 1 0 3.8 0a1.9 1.9 0 1 0 -3.8 0ZM12.8 14.6a1.4 1.4 0 1 0 2.8 0a1.4 1.4 0 1 0 -2.8 0ZM12.3 19.4a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0 -2.6 0Z\"/>",
    Rot: "<ellipse cx=\"12\" cy=\"5\" rx=\"3.3\" ry=\"4.4\" transform=\"rotate(0 12 5)\"/><ellipse cx=\"18.66\" cy=\"9.84\" rx=\"3.3\" ry=\"4.4\" transform=\"rotate(72 18.66 9.84)\"/><ellipse cx=\"16.11\" cy=\"17.66\" rx=\"3.3\" ry=\"4.4\" transform=\"rotate(144 16.11 17.66)\"/><ellipse cx=\"7.89\" cy=\"17.66\" rx=\"3.3\" ry=\"4.4\" transform=\"rotate(216 7.89 17.66)\"/><ellipse cx=\"5.34\" cy=\"9.84\" rx=\"3.3\" ry=\"4.4\" transform=\"rotate(288 5.34 9.84)\"/><circle cx=\"12\" cy=\"12\" r=\"2.3\"/>",
    Bleed: "<path d=\"M10 1.6C13 6.4 16.2 9.8 16.2 13.8A6.2 6.2 0 0 1 3.8 13.8C3.8 9.8 7 6.4 10 1.6ZM17.7 6.6a1.7 1.7 0 1 0 3.4 0a1.7 1.7 0 1 0 -3.4 0ZM17.7 15.4a2.1 2.1 0 1 0 4.2 0a2.1 2.1 0 1 0 -4.2 0ZM13.3 21.6a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0 -2.6 0Z\"/>",
    Frost: "<path d=\"M12 12L12 2M12 5.6L9.72 3.07M12 5.6L14.28 3.07M12 12L20.66 7M17.54 8.8L18.59 5.57M17.54 8.8L20.87 9.51M12 12L20.66 17M17.54 15.2L20.87 14.49M17.54 15.2L18.59 18.43M12 12L12 22M12 18.4L14.28 20.93M12 18.4L9.72 20.93M12 12L3.34 17M6.46 15.2L5.41 18.43M6.46 15.2L3.13 14.49M12 12L3.34 7M6.46 8.8L3.13 9.51M6.46 8.8L5.41 5.57\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
    Sleep: "<path d=\"M2.5 11Q12 19 21.5 11M5.92 13.36L4.4 16.18M9.91 14.81L9.33 17.95M14.09 14.81L14.67 17.95M18.08 13.36L19.6 16.18\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/><path d=\"M15.5 1.8H20.6L15.5 6.6H20.6\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
    Madness: "<path d=\"M2 15.5Q12 6 22 15.5Q12 25 2 15.5Z\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/><circle cx=\"12\" cy=\"15.5\" r=\"3\"/><path d=\"M12 1C13.8 3.4 14.6 5.2 13.4 8.2H10.6C9.4 5.2 10.2 3.4 12 1ZM6.4 4.6C7.8 6.2 8.4 7.6 7.8 9.6L6 10.4C5 8.6 5.2 6.6 6.4 4.6ZM17.6 4.6C18.8 6.6 19 8.6 18 10.4L16.2 9.6C15.6 7.6 16.2 6.2 17.6 4.6Z\"/>",
    Blight: "<path fill-rule=\"evenodd\" d=\"M12 1.8C6.6 1.8 2.9 5.4 2.9 10c0 2.7 1.3 4.8 3.4 6v3.4c0 .9.6 1.5 1.5 1.5h8.4c.9 0 1.5-.6 1.5-1.5V16c2.1-1.2 3.4-3.3 3.4-6 0-4.6-3.7-8.2-9.1-8.2ZM5.8 10.4a2.3 2.3 0 1 0 4.6 0a2.3 2.3 0 1 0 -4.6 0ZM13.6 10.4a2.3 2.3 0 1 0 4.6 0a2.3 2.3 0 1 0 -4.6 0ZM12 13.6 13.3 16H10.7Z\"/>",
  };
  ICON.Standard = ICON.Physical;
  // the game's own damage type and status icons, inlined at build time (tools/game-icons); the drawings above
  // stand in without them
  const IMG = /*@game-icons*/{};
  IMG.Standard = IMG.Physical;
  // run.weak: {dmg: [{n, c}], st: [{n, c}]} (an older planner sends just the damage list)
  const col = c => /^#[0-9a-f]{6}$/i.test(c || '') ? c : '#C9D1DC';
  function weakHtml(w) {
    if (!w) return '';
    const dmg = Array.isArray(w) ? w : (w.dmg || []), st = Array.isArray(w) ? [] : (w.st || []);
    if (!dmg.length && !st.length) return '<div class="oc-weak"><span class="oc-none">No weakness</span></div>';
    // icons only; the name stays as the tag's title and for screen readers (a type with no icon shows its name)
    // a status may carry lv: 1 builds up easily, 2 slower, 3 very slowly (a green, yellow or red bar under it)
    const tag = (x, cls) => {
      const lv = [1, 2, 3].includes(x.lv) ? x.lv : 0, name = esc(x.n + ['', ', builds up easily', ', builds up slower', ', builds up very slowly'][lv]);
      cls += lv ? ' oc-lv' + lv : '';
      return IMG[x.n]
        ? `<span class="oc-tag${cls}" title="${name}" role="img" aria-label="${name}"><b><img src="${IMG[x.n]}" alt=""></b></span>`
        : `<span class="oc-tag${cls}" style="--c:${col(x.c)}" title="${name}" role="img" aria-label="${name}">${ICON[x.n] ? `<svg viewBox="0 0 24 24" aria-hidden="true">${ICON[x.n]}</svg>` : esc(x.n)}</span>`;
    };
    // damage types, a divider, then statuses, all in one row
    return `<div class="oc-weak">${dmg.map(x => tag(x, '')).join('')}${dmg.length && st.length ? '<i class="oc-sep"></i>' : ''}${st.map(x => tag(x, ' oc-st')).join('')}</div>`;
  }
  // A day (Day I, Day II) runs 14 minutes from its title: the first circle starts closing at 4:30 and is closed at 7:30,
  // the second starts at 11:00, and when it closes at 14:00 the night boss comes (players' measurements).
  const DAY_CLOSE = [[270, 450], [660, 840]], DAY_END = 840;
  const mmss = x => { x = Math.max(0, Math.ceil(x)); return Math.floor(x / 60) + ':' + String(x % 60).padStart(2, '0'); };
  // the key that starts a timer, as people say it
  const presses = (k, n) => esc(keyName(k) || 'Hotkey') + ([2, 3].includes(+n) ? ' ×' + n : '');
  // the day: Day I / Day II at the left, what comes next and its time big at the right, under it the day's bar (the
  // stretches where a circle closes lit, the part gone dimmed, a mark where you are) with the timings under it.
  // No red here: the closing stretches and the last minute are in the Everdark violet.
  function dayHtml(cfg, day, tz) {
    const mkc = /^#[0-9a-f]{6}$/i.test(cfg.mk || '') ? cfg.mk : '#ffffff', pc = x => (Math.min(x, DAY_END) / DAY_END * 100).toFixed(2);
    const ticks = cfg.dayTicks !== true ? '' : `<div class="oc-dticks">${[[270, '4:30'], [450, '7:30'], [660, '11:00'], [840, '14:00']].map(([x, t]) => `<span style="left:${pc(x)}%">${t}</span>`).join('')}</div>`;
    const bar = s => `<div class="oc-dtw" style="--mkc:${mkc}"><div class="oc-dtrack">${DAY_CLOSE.map(([a, b]) => `<i style="left:${pc(a)}%;width:${(+pc(b) - +pc(a)).toFixed(2)}%"></i>`).join('')}${s == null ? '' : `<s style="width:${pc(s)}%"></s>`}</div>${s == null ? '' : `<b style="left:${pc(s)}%"></b>`}</div>` + ticks;
    // before it starts: just its name over the bar
    const idleLine = w => `<div class="oc-dl oc-idle${w ? ' oc-wait' : ''}"${w ? ' aria-hidden="true"' : ''}><span class="oc-dn">Day</span></div>`;
    const runLine = (n, lab, left, w) => `<div class="oc-dl${w ? ' oc-wait' : ''}"${w ? ' aria-hidden="true"' : ''}><span class="oc-dn">${n}</span>${left == null ? `<span class="oc-dbig oc-dword">${lab}</span>` : `<span class="oc-dlab">${lab}</span><span class="oc-dbig">${mmss(left)}</span>`}</div>`;
    if (!day) return `<div class="oc-sec oc-day oc-idle${tz ? ' oc-tidez' : ''}"><div class="oc-stack">${runLine('Day I', 'Circle closes', 450, 1)}${idleLine(0)}</div>${bar(null)}</div>`;
    const s = day.s, n = day.n === 2 ? 'Day II' : 'Day I';
    const [lab, left, hot] = s < 270 ? ['Circle in', 270 - s, 0] : s < 450 ? ['Circle closes', 450 - s, 1] : s < 660 ? ['Next circle', 660 - s, 0] : s < DAY_END ? ['Boss in', DAY_END - s, s >= DAY_END - 60] : ['Night boss', null, 1];
    return `<div class="oc-sec oc-day${hot ? ' oc-dhot' : ''}${tz ? ' oc-tidez' : ''}"><div class="oc-stack">${runLine(n, lab, left, 0)}${left == null ? runLine(n, 'Boss in', 60, 1) : ''}${idleLine(1)}</div>${bar(s)}</div>`;
  }
  // live: a match is going on (the game open, the run started); before that the day timer only keeps its place
  function render(cfg, run, t, moving, day, live) {
    cfg = cfg || {};
    // The cycle counts from the start point up to the cycle length, then from 0 again. Zones colour parts of it:
    // green safe, red danger, white where no zone is set. A zone may wrap past the end (15 to 2).
    const C = Math.max(1, +cfg.cycle || 20), zones = Array.isArray(cfg.zones) ? cfg.zones : [];
    const inZone = (z, x) => z.a === z.b ? false : z.a < z.b ? (x >= z.a && x < z.b) : (x >= z.a || x < z.b);
    const zoneAt = x => zones.find(z => inZone(z, x)) || null;
    const zname = z => z ? (z.c === 'r' ? 'Danger' : 'Safe') : '';
    const stateOf = z => z ? (z.c === 'r' ? 'danger' : 'safe') : 'run';
    function nextChange(x) {
      const cur = zoneAt(x); let best = null;
      for (const z of zones) for (const e of [z.a, z.b]) { let d = (e - x + C) % C; if (d < 0.05) d += C; if (best === null || d < best) best = d; }
      if (best === null || best >= C) return null;
      const nx = zoneAt((x + best + 0.01) % C);
      if (nx === cur) return null;
      return nx ? `${zname(nx)} in ${best.toFixed(1)} s` : `${zname(cur)} ends in ${best.toFixed(1)} s`;
    }
    function track(x) {
      const segs = [];
      for (const z of zones) {
        const parts = z.a === z.b ? [] : z.a < z.b ? [[z.a, z.b - z.a]] : [[z.a, C - z.a], [0, z.b]];
        for (const [p, w] of parts) segs.push(`<i class="oc-${z.c === 'r' ? 'r' : 'g'}" style="left:${(p / C * 100).toFixed(2)}%;width:${(w / C * 100).toFixed(2)}%"></i>`);
      }
      // the bar can be made much taller, so it reads at a glance; the playhead grows with it
      const h = Math.max(4, Math.min(80, +cfg.barH || 8)), mk = h >= 28 ? 5 : h >= 16 ? 4 : 3, at = x == null ? null : (x / C * 100).toFixed(2);
      // the playhead's colour (white or cyan)
      const mkc = /^#[0-9a-f]{6}$/i.test(cfg.mk || '') ? cfg.mk : '#ffffff';
      return `<div class="oc-trackw" style="--mk:${mk}px;--mkc:${mkc}"><div class="oc-track" style="height:${h}px">${segs.join('')}${at == null ? '' : `<s style="width:${at}%"></s>`}</div>${at == null ? '' : `<b style="left:${at}%"></b>`}</div>`;
    }
    // before the timer starts: one quiet line, its name and the start key you bound (the big numbers and the bar come
    // when it runs); after that there are no labels at all
    const readyLine = w => `<div class="oc-dl oc-idle${w ? ' oc-wait' : ''}"${w ? ' aria-hidden="true"' : ''}><span class="oc-dn">Dreg timer</span>${cfg.key ? `<span class="oc-dt">${presses(cfg.key, cfg.press)}</span>` : ''}</div>`;
    // what the running timer shows (the big line, the hint, the bar); `w`: invisible, only keeping its place
    function running(x, w) {
      const bar = cfg.showBar !== false, nums = cfg.showTime !== false, names = cfg.showZone !== false;
      const z = x == null ? null : zoneAt(x), nx = x == null ? null : nextChange(x);
      // without the seconds, the zone name takes the big line (nothing there outside a zone)
      const main = nums ? `<div class="oc-main"><span class="oc-big">${(x || 0).toFixed(1)}<small>s</small></span>${(z || w) && names ? `<span class="oc-zl">${zname(z) || 'Safe'}</span>` : ''}</div><span class="oc-hint">${nx || '&nbsp;'}</span>`
        : (z || w) && names ? `<div class="oc-main"><span class="oc-zbig">${zname(z) || 'Safe'}</span></div>` : '';
      return `<div class="oc-sec${w ? ' oc-wait' : ''}"${w ? ' aria-hidden="true"' : ''}>${main}${bar ? track(w ? null : x) : ''}</div>`;
    }
    function full(x) {
      if (x == null) return { state: 'idle', html: `<div class="oc-sec oc-tm oc-idle"><div class="oc-stack">${running(null, 1)}${readyLine(0)}</div></div>` };
      const state = stateOf(zoneAt(x));
      return { state, html: `<div class="oc-sec oc-tm oc-${state}"><div class="oc-stack">${running(x, 0)}${readyLine(1)}</div></div>` };
    }
    // simple: once it runs, nothing of its own on the card, only the card's frame in the zone's colour (its line stays
    // as an empty place, so the card keeps its size)
    function simple(x) {
      if (x == null) return { state: 'idle', html: `<div class="oc-sec oc-tm oc-idle">${readyLine(0)}</div>` };
      return { state: stateOf(zoneAt(x)), html: '', keep: `<div class="oc-sec oc-tm oc-wait" aria-hidden="true">${readyLine(0)}</div>` };
    }
    let html = '', state = null; const part = {nl: '', day: '', dreg: ''};
    // the Nightlord's name, its expedition's (cfg.nlName 'exp') or both, the expedition small under the name ('both');
    // what it's weak to in a row under that
    const ev = run && run.ev ? '<span class="oc-ev">Everdark</span> ' : '';
    const medal = run && IMG['NL' + run.nl] ? `<span class="oc-nlbg" aria-hidden="true"><img src="${IMG['NL' + run.nl]}" alt=""></span>` : '';
    if (cfg.nl !== false && run) html += part.nl = `<div class="oc-sec oc-nl">${medal}<div class="oc-id"><div class="oc-name">${ev}${esc(cfg.nlName === 'exp' ? run.title : run.name)}</div>${cfg.nlName === 'both' ? `<div class="oc-sub">${esc(run.title)}</div>` : ''}</div>`
      + weakHtml(run.weak) + '</div>';
    // no run yet: the Nightlord's place stays, an empty frame at the size it will take (a name, the second name line if shown,
    // a row of icons with a status bar), so the card is its real size before the run too and nothing jumps when it starts
    else if (cfg.nl !== false) html += part.nl = `<div class="oc-sec oc-nl oc-wait" aria-hidden="true"><div class="oc-id"><div class="oc-name">&nbsp;</div>${cfg.nlName === 'both' ? '<div class="oc-sub">&nbsp;</div>' : ''}</div><div class="oc-weak"><span class="oc-tag oc-st oc-lv1"><b></b></span></div></div>`;
    // before a match the day timer isn't shown, but its place stays (an empty frame like the Nightlord's), so you see
    // the card at its real size and where everything will be
    // Night's Tide: a weapon you carry takes more damage from it (run.tide); shown as the day timer's red frame, the closing
    // stretches on its bar in red, or a red square of its own
    const tide = !!(run && run.tide && cfg.tide !== false), tFrame = tide && cfg.tideFrame !== false, tZone = tide && cfg.tideZone === true, tSq = tide && cfg.tideSq === true;
    if (cfg.day !== false) html += part.day = live || day || moving ? dayHtml(cfg, day, tZone) : dayHtml(cfg, null, tZone).replace(/<div class="oc-sec oc-day oc-idle/, '<div aria-hidden="true" class="oc-sec oc-day oc-wait oc-idle');
    if (tSq) part.tide = '<div class="oc-tsq" role="img" aria-label="Night\'s Tide: a weapon you carry takes more damage from it"></div>';
    if (cfg.timer !== false) { const r = cfg.simple === true ? simple(t) : full(t); html += r.html || (html && r.keep) || ''; part.dreg = r.html || r.keep || ''; state = r.state; }
    // a simple timer on an otherwise empty card: the card is just a square filled with the zone's colour
    if (!html && state && state !== 'idle') html = `<div class="oc-sec oc-sbox oc-${state}"></div>`;
    if (!html && moving) html = '<div class="oc-sec"><span class="oc-hint">Drag me</span></div>';
    const cls = 'oc' + (state === 'danger' ? ' oc-alert' : state === 'safe' ? ' oc-calm' : '') + (moving ? ' oc-move' : '');
    // how solid the card's dark background is, 0 to 1 (cfg.bg is 0 to 100); the host sets it as --oc-bga
    const bga = Math.min(100, Math.max(0, cfg.bg == null || isNaN(+cfg.bg) ? 70 : +cfg.bg)) / 100;
    return { html, cls, empty: !html, state, bga, part, tFrame };
  }
  // the timer's place while you move the overlay: mid safe zone, so the card shows as it does in a run, not idle
  function sample(cfg) {
    const C = Math.max(1, +(cfg || {}).cycle || 20), z = ((cfg || {}).zones || []).find(z => z.c === 'g' && z.a !== z.b);
    return z ? (z.a + ((z.b - z.a + C) % C) / 2) % C : +(cfg || {}).start || 0;
  }
  // the day timer while you move the overlay: Day I, first circle closing, so the bar shows
  const daySample = () => ({ s: 330, n: 1 });
  // The overlay as separate blocks: the Nightlord, the day timer and the Dreglord timer, each its own card (the timer's
  // frame takes its zone's colour). Returns [{id, html, cls}] for the blocks that are on, and the background's opacity
  const ORDER = ['nl', 'day', 'dreg', 'tide'];
  function blocks(cfg, run, t, moving, day, live) {
    const r = render(cfg, run, t, moving, day, live), fr = cfg && cfg.frame === false ? ' oc-nofr' : '', mv = moving ? ' oc-move' : '';
    const list = ORDER.filter(k => r.part[k]).map(k => ({ id: k, html: r.part[k],
      cls: k === 'tide' ? 'oc oc-tq' + mv : 'oc' + (k === 'dreg' && r.state === 'danger' ? ' oc-alert' : k === 'dreg' && r.state === 'safe' ? ' oc-calm' : '') + (k === 'day' && r.tFrame ? ' oc-tide' : '') + fr + mv }));
    if (!list.length && moving) list.push({ id: 'none', html: '<div class="oc-sec"><span class="oc-hint">Drag me</span></div>', cls: 'oc oc-move' });
    return { list, bga: r.bga, state: r.state };
  }
  // Puts the blocks into a layout element (made .oc-lay), each where cfg.lay says ({nl: [x, y], ...}, in the card's own
  // pixels, before Size) and as big as cfg.bz says, or stacked under each other as the one card used to be. A Nightlord with blocks docked at its
  // side grows to their height, so two timers fit beside it. Returns the blocks' elements and the layout's size
  function place(el, b, cfg, compact) {
    el.classList.add('oc-lay'); el.style.setProperty('--oc-bga', b.bga);
    // (other things in the layout, like the size buttons while you move it, are left alone)
    const have = new Map([...el.children].filter(c => c.dataset.b).map(c => [c.dataset.b, c]));
    // each block's own size (cfg.bz: {nl: 1.2, ...}, from its corner button while you move it), on top of Size
    const bz = cfg && cfg.bz && typeof cfg.bz === 'object' ? cfg.bz : {};
    const S = k => { const v = +bz[k]; return v >= .5 && v <= 3 ? v : 1; };
    const els = b.list.map(x => { let d = have.get(x.id); if (!d) { d = document.createElement('div'); d.dataset.b = x.id; } have.delete(x.id);
      if (d.className !== x.cls) d.className = x.cls; if (d.innerHTML !== x.html) d.innerHTML = x.html; d.style.height = '';
      const s = S(x.id), tf = s === 1 ? '' : `scale(${s})`; if (d.style.transform !== tf) { d.style.transform = tf; d.style.transformOrigin = tf ? '0 0' : ''; }
      return d; });
    have.forEach(d => d.remove()); els.forEach(d => { if (d.parentNode !== el) el.appendChild(d); });
    // a block's size on the layout, its own size included
    const ow = d => d.offsetWidth * S(d.dataset.b), oh = d => d.offsetHeight * S(d.dataset.b);
    const lay = cfg && cfg.lay && typeof cfg.lay === 'object' ? cfg.lay : null;
    let y = 0; const pos = {};
    els.forEach(d => { const k = d.dataset.b, p = lay && Array.isArray(lay[k]) ? lay[k] : null;
      pos[k] = p ? [+p[0] || 0, +p[1] || 0] : [0, y]; if (!p) y += oh(d); });
    // a block docked at the Nightlord's left or right side: the Nightlord reaches down as far as they do
    const nl = els.find(d => d.dataset.b === 'nl');
    if (nl) { const [nx, ny] = pos.nl, nw = ow(nl), nh = oh(nl); let bot = ny + nh;
      els.forEach(d => { if (d === nl) return; const [x, yy] = pos[d.dataset.b], w = ow(d), h = oh(d);
        if ((Math.abs(x - (nx + nw)) < 2 || Math.abs(x + w - nx) < 2) && yy < ny + nh + 2 && yy + h > ny - 2 && yy >= ny - 2) bot = Math.max(bot, yy + h); });
      if (bot > ny + nh) nl.style.height = (bot - ny) / S('nl') + 'px'; }
    // compact (the Settings preview): blocks spread to the screen's corners are drawn close, with any empty stretch wider
    // than 24 px across or down cut to 24 px; blocks docked together stay as they are
    if (compact) for (const ax of [0, 1]) {
      const iv = els.map(d => { const a = pos[d.dataset.b][ax]; return [a, a + (ax ? oh(d) : ow(d))]; }).sort((p, q) => p[0] - q[0]);
      const cuts = []; let end = iv.length ? iv[0][1] : 0;
      for (const [a, e] of iv.slice(1)) { if (a - end > 24) cuts.push([end, a - end - 24]); end = Math.max(end, e); }
      const lo = iv.length ? iv[0][0] : 0;
      els.forEach(d => { const k = d.dataset.b, v = pos[k][ax]; let sh = lo; cuts.forEach(([at, by]) => { if (v >= at) sh += by; }); pos[k] = ax ? [pos[k][0], v - sh] : [v - sh, pos[k][1]]; });
    }
    let W = 0, H = 0; const sz = {};
    els.forEach(d => { const [x, yy] = pos[d.dataset.b], w = ow(d), h = oh(d); sz[d.dataset.b] = [w, h];
      d.style.left = x + 'px'; d.style.top = yy + 'px'; W = Math.max(W, x + w); H = Math.max(H, yy + h); });
    el.style.width = W + 'px'; el.style.height = H + 'px';
    return { els, w: W, h: H, pos, sz };
  }

  // The OBS page's row (the planner sends d; the page and the Settings preview both draw it with this), left to right:
  //   d.me:    your Deep of Night depth and rating {dep, rate}, or null (a dash in its place)
  //   d.today: today's finished runs {w, l, d} (d the rating change, null with no Deep of Night run), since Reset if later
  //   d.run:   this run {nl, ev, dep, name, hidden}, or null between runs; hidden: the game doesn't show it yet
  //   d.show:  which of the three to show {rate, today, nl} (all by default)
  //   d.size:  the row's size in percent (100 as made)
  //   d.tr:    how see-through its background is, in percent (30 as the overlay); d.frame: false takes the line round it off
  // The rating and Today keep one width whatever their numbers; the Nightlord, whose name's length changes, is last, so
  // only the row's right end moves with it.
  function obs(d) {
    d = d || {};
    const sh = Object.assign({ rate: true, today: true, nl: true }, d.show || {});
    const s = [], fmt = n => Math.round(n).toLocaleString('en-US'), dep = n => n >= 1 && n <= 5 && IMG['dep' + n] ? IMG['dep' + n] : '';
    // no words where an icon already says it: the depth badge, the Nightlord's medallion with its depth in the corner
    if (sh.rate) s.push(d.me
      ? `<div class="ob-s ob-rate">${dep(d.me.dep) ? `<img class="ob-dep" src="${dep(d.me.dep)}" alt="">` : '<span class="ob-dep" aria-hidden="true"></span>'}<div class="ob-t"><b class="ob-v">${fmt(d.me.rate)}</b></div></div>`
      : '<div class="ob-s ob-rate"><span class="ob-dep" aria-hidden="true"></span><div class="ob-t"><b class="ob-v ob-m">—</b></div></div>');
    // today: the wins and losses small beside its name, the rating change for the day big under them
    const t = d.today;
    if (sh.today && t) s.push(`<div class="ob-s ob-day"><div class="ob-t"><span class="ob-k">Today <b class="ob-g">${t.w}</b> W <b class="ob-b">${t.l}</b> L</span><b class="ob-v">${t.d == null ? '<span class="ob-m">—</span>' : t.d > 0 ? `<span class="ob-g">▲ +${fmt(t.d)}</span>` : t.d < 0 ? `<span class="ob-b">▼ −${fmt(-t.d)}</span>` : '<span class="ob-m">±0</span>'}</b></div></div>`);
    const r = d.run;
    if (sh.nl && r) {
      const hid = '<svg viewBox="0 0 46 46" aria-hidden="true"><circle cx="23" cy="23" r="20" fill="rgba(9,14,24,.6)" stroke="#8E9AB0" stroke-width="2"/><text x="23" y="31" text-anchor="middle" font-family="EB Garamond,Georgia,serif" font-size="24" font-weight="600" fill="#AFC3E3">?</text></svg>';
      const pic = r.hidden ? hid : IMG['NL' + r.nl] ? `<img src="${IMG['NL' + r.nl]}" alt="">` : hid;
      const sd = dep(r.dep) ? `<img class="ob-sd" src="${dep(r.dep)}" alt="">` : '';
      // Everdark: the name in its violet, no word for it
      const nm = r.hidden ? 'Hidden' : r.ev ? `<span class="oc-ev">${r.name}</span>` : r.name;
      s.push(`<div class="ob-s ob-lord"><span class="ob-nl">${pic}${sd}</span><div class="ob-t"><b class="ob-v">${nm}</b></div></div>`);
    }
    // between runs its place stays, with a dash
    else if (sh.nl) s.push('<div class="ob-s ob-lord"><span class="ob-nl"><svg viewBox="0 0 46 46" aria-hidden="true"><circle cx="23" cy="23" r="20" fill="none" stroke="#8E9AB0" stroke-opacity=".5" stroke-width="2" stroke-dasharray="4 4"/></svg></span><div class="ob-t"><b class="ob-v ob-m">—</b></div></div>');
    if (!s.length) return '';
    const st = [`--oc-bga:${(100 - Math.min(100, Math.max(0, d.tr == null || isNaN(+d.tr) ? 30 : +d.tr))) / 100}`];
    if (+d.size > 0 && +d.size !== 100) st.push(`zoom:${Math.min(300, Math.max(25, +d.size)) / 100}`);
    return `<div class="oc ob${sh.rate ? ' ob-wd' : ''}${d.frame === false ? ' oc-nofr' : ''}" style="${st.join(';')}">${s.join('')}</div>`;
  }
  g.NROverlayCard = { css: CSS, obs, render, blocks, place, sample, daySample, icon: n => ICON[n] || '', img: n => IMG[n] || '' };
})(window);
