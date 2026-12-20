// The map overlay's drawing, shared by its window over the game and the preview in Settings > Overlay > Map.
// For a seed (the map pattern the save keeps): the castle (who holds the courtyard, the basement and roof bosses), the
// field bosses (formidable: red diamonds, minor: orange dots, as the game groups their map icons) and the evergaols,
// on the 1536 x 1536 map, as an SVG that fills its box. The data comes from the game's regulation.bin (tools/gen-map.py).
(function(g){
  const DATA = /*@map-data*/null;
  const COURT = ['Banished Knights', 'Trolls', 'Crucible Knights'];
  const RED = '#ff4d4d', ORANGE = '#ffa632', GOLD = '#ffd75a', PURPLE = '#c98cff', DPURPLE = '#8848d8', BLUE = '#5aa9e6';
  // how wide a name is drawn (27px bold, its outline included): measured where there's a page, else guessed
  let ctx = null;
  try { ctx = document.createElement('canvas').getContext('2d'); ctx.font = '700 27px system-ui,Segoe UI,sans-serif'; } catch(e) { ctx = null; }
  const textWidth = t => ctx ? ctx.measureText(t).width + 8 : t.length * 15 + 8;
  // the short names the overlay shows by default; a player's own (opt.names, full name: short) go over them, and an
  // empty one shows the full name. LABELS are the overlay's own words, renamed the same way
  const LABELS = ['Night I', 'Night II', 'Castle', 'Basement', 'Roof', 'Day I', 'Day II'];
  const SHORT = {"Night I": "N1", "Night II": "N2", "Draconic Tree Sentinel": "DTS", "Tree Sentinel": "TS", "Royal Carian Knight": "Loretta", "Bell Bearing Hunter": "BBH", "Flying Dragon": "Dragon", "Ulcerated Tree Spirit": "Worm", "Ancestor Spirit": "Deer", "Black Blade Kindred": "BBK", "Erdtree Avatar": "Tree", "Magma Wyrm": "Makar", "Death Rite Bird": "Chiken", "Red Wolf of Radagon": "Red Wolf", "Leonine Misbegotten": "Leonine", "Elder Lion": "Lion", "Royal Revenant": "Revenant", "Night's Cavalry": "Nightrider", "Grafted Scion": "Grafted", "Ancient Hero of Zamor": "Zamor", "Miranda Blossom": "Miranda", "Golden Hippopotamus": "Hippo", "Demi-Human Queen": "Maggie", "Banished Knights": "Banisheds", "Crucible Knights": "Crucibles", "Black Knife Assassin": "Black Knife", "Duke's Dear Freja": "Freja", "Large Wormface": "Wormface", "Battlefield Commander": "Commander", "Valiant Gargoyle": "Gargoyle", "Tibia Mariner": "Tibia", "Great Wyrm": "Makar", "Centipede Demon": "Centipede", "Fallingstar Beast": "Fallingstar", "Godrick the Grafted": "Godrick", "Nameless King": "Nameless", "Dancer of the Boreal Valley": "Dancer", "Divine Beast and Curseblade": "Belurat duo", "Demon from Below": "Demons", "Great Red Bear": "Red Bear", "Divine Beast Dancing Lion": "Dancing Lion", "Artorias": "GOAT", "Alabaster Lord": "Alabaster", "Dragonkin Soldier": "Dragonkin", "Godskin Apostle": "Apostle", "Godskin Noble": "Noble", "Grave Warden Duelist": "Duelist", "Nox Swordstress": "Nox"};
  const esc = s => String(s).replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
  // what a seed holds: {castle: {court, basement, roof, x, y} | null, night: [Night I's boss, Night II's] ('' unknown), zones,
  // sites: [{k: 'formidable'|'minor'|'evergaol'|'oldgaol', x, y, name}], event: {name, day} | null}
  function pattern(seed){
    const p = DATA && DATA.p[String(seed)]; if (!p) return null; const N = DATA.names;
    const K = ['', 'formidable', 'minor', 'evergaol', 'oldgaol'];
    return {
      castle: p.c ? {court: COURT[p.c[0]] || '', basement: N[p.c[1]] || '', roof: N[p.c[2]] || '', x: p.c[3], y: p.c[4]} : null,
      night: p.n ? p.n.map(i => N[i] || '') : ['', ''],
      extra: p.x ? p.x.map(i => i < 0 ? null : N[i] || '') : [null, null],   // a second boss that night: null none, '' unknown
      zones: p.z || null,   // where each night's circle closes: [[x, y] Night I, [x, y] Night II]
      sites: p.s.map(([k, x, y, n]) => ({k: K[k], x, y, name: N[n] || ''})),
      event: p.e ? {name: N[p.e[0]] || '', day: p.e[1]} : null,   // the day's event, and from which day
      towers: (p.t || []).map(([x, y, ...b]) => ({x, y, bosses: b.map(i => N[i] || '')})),   // Great Hollow's boss rush: three bosses, first one first
    };
  }
  // the SVG: show = {castle, formidable, minor, evergaol, night, icons (false: names only, over the game's own icons)}; opt.grid draws the 8 x 8 lines, opt.outline SVG under it all,
  // opt.frame a dashed edge (while you move it), opt.opacity (0..1) how solid the marks and names are
  function svg(seed, show, opt){
    opt = opt || {}; const p = pattern(seed); show = show || {};
    const own = opt.names || {}, SN = n => { const v = n in own ? own[n] : SHORT[n]; return v ? v : n; };
    const I = show.icons !== false, T = (x, y, t, c, a) => `<text x="${x}" y="${y}" fill="${c}" ${a || ''}>${esc(t)}</text>`;
    let out = '';
    // opt.outline: SVG drawn under it all, on the 1536 x 1536 map (the coast and the like, in the Settings preview)
    const under = opt.outline || '';
    if (opt.grid) for (let i = 1; i < 8; i++) out += `<line x1="${i*192}" y1="0" x2="${i*192}" y2="1536"/><line x1="0" y1="${i*192}" x2="1536" y2="${i*192}"/>`;
    if (opt.grid) out = `<g stroke="rgba(255,255,255,.22)" stroke-width="2">${out}</g>`;
    out = under + out;
    if (opt.frame) out += `<rect x="3" y="3" width="1530" height="1530" fill="rgba(20,24,40,.25)" stroke="${GOLD}" stroke-width="6" stroke-dasharray="24 16"/>`;
    if (p){
      // the marks first, then the names: each name right of its mark, nudged up or down when another mark, a name or the
      // castle's lines are in the way
      const W = textWidth, H = 30, taken = [];
      const free = b => b[0] >= 0 && b[2] <= 1536 && b[1] >= 0 && b[3] <= 1536 && !taken.some(o => b[0] < o[2] && b[2] > o[0] && b[1] < o[3] && b[3] > o[1]);
      const names = [];   // [x, y, the mark's half size, text, colour], placed after every mark is known
      // the day's event, in the top left corner: what it is and from which day
      if (p.event && p.event.name){
        const t = `${SN(p.event.name)} (${SN(p.event.day === 2 ? 'Day II' : 'Day I')})`;
        out += T(24, 46, t, GOLD); taken.push([20, 16, 28 + W(t), 52]);
      }
      for (const s of p.sites){
        // the old evergaol (the event's own) goes with the evergaols, in a darker purple
        const og = s.k === 'oldgaol', k = og ? 'evergaol' : s.k, col = og ? DPURPLE : PURPLE;
        if (!show[k]) continue;
        const {x, y} = s;
        if (I) out += k === 'formidable' ? `<path d="M${x} ${y-15}L${x+15} ${y}L${x} ${y+15}L${x-15} ${y}Z" fill="${RED}" stroke="#000" stroke-width="5"/>`
          : k === 'minor' ? `<circle cx="${x}" cy="${y}" r="12" fill="${ORANGE}" stroke="#000" stroke-width="5"/>`
          : `<circle cx="${x}" cy="${y}" r="12" fill="none" stroke="${col}" stroke-width="5"/>`;
        taken.push([x - 17, y - 17, x + 17, y + 17]);
        names.push([x, y, k === 'formidable' ? 17 : 15, k === 'evergaol' ? SN(s.name) || 'Evergaol' : SN(s.name), k === 'formidable' ? RED : k === 'minor' ? ORANGE : col]);
      }
      // each night's boss, where it waits: the circle the night's zone closes to (radius 40)
      if (p.zones && show.night) p.zones.forEach(([x, y], i) => {
        // a black ring under the dashes so they read on dark and light ground alike; it goes with the icons, the name stays
        if (I) out += `<circle cx="${x}" cy="${y}" r="40" fill="rgba(90,169,230,.3)" stroke="#000" stroke-width="9"/>`
          + `<circle cx="${x}" cy="${y}" r="40" fill="none" stroke="#2f6fb3" stroke-width="5" stroke-dasharray="14 9"/>`;
        taken.push([x - 44, y - 44, x + 44, y + 44]);
        const pre = `${SN(i ? 'Night II' : 'Night I')}: `;
        // a second boss that night: its name on the line below, under the first boss's
        names.push([x, y, 45, pre + (SN(p.night[i]) || '?'), BLUE, p.extra[i] != null ? SN(p.extra[i]) || '?' : '', W(pre) - 8]);
      });
      // the castle's three lines stay where they are, right of its square
      const c = p.castle;
      if (c && show.castle){
        // the castle is always in the middle of the map, so no square: its three lines sit right on it, a little to the left
        const L = [`${SN('Castle')}: ${SN(c.court)}`, `${SN('Basement')}: ${SN(c.basement)}`, `${SN('Roof')}: ${SN(c.roof)}`];
        const cw = Math.max(...L.map(W)), x0 = c.x - cw / 2 - 40;
        taken.push([x0 - 4, c.y - 48, x0 + cw, c.y + 48]);
        L.forEach((t, i) => { out += T(Math.round(x0), c.y - 24 + i * 32, t, GOLD); });
      }
      // Great Hollow's boss-rush towers: the three bosses stacked like its floors, the first at the bottom
      if (show.formidable) for (const t of p.towers){
        const {x, y} = t, L = t.bosses.map(b => SN(b) || '?').reverse(), tw = Math.max(...L.map(W));
        if (I) out += `<rect x="${x-13}" y="${y-13}" width="26" height="26" fill="${RED}" stroke="#000" stroke-width="5"/>`;
        taken.push([x - 17, y - 17, x + 17, y + 17], [x + 20, y - 48, x + 20 + tw, y + 48]);
        L.forEach((b, i) => { out += T(x + 22, y - 24 + i * 32 + 10, b, RED); });
      }
      for (const [x, y, r, t, col, sub, sx = 0] of names){
        if (!t) continue; const w = sub ? Math.max(W(t), sx + W(sub)) : W(t), h = sub ? H + 32 : H;
        // always right of the mark; if that spot is taken, a little higher or lower, still on the right
        const spots = [0, -16, 16, -32, 32, -48, 48, -64, 64].map(dy => [x + r + 5, y - 13 + dy]);
        const at = spots.find(q => free([q[0], q[1], q[0] + w, q[1] + h])) || spots[0];
        taken.push([at[0], at[1], at[0] + w, at[1] + h]);
        out += T(Math.round(at[0]), Math.round(at[1] + 22), t, col);
        if (sub) out += T(Math.round(at[0] + sx), Math.round(at[1] + 54), sub, col);
      }
    }
    // labels: bold, black outline so they read on the map
    const op = opt.opacity == null ? 1 : Math.min(1, Math.max(0, +opt.opacity));
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1536 1536" preserveAspectRatio="xMidYMid meet" width="100%" height="100%" style="display:block"><g font-family="system-ui,Segoe UI,sans-serif" font-weight="700" font-size="27" paint-order="stroke" stroke="#000" stroke-width="8" stroke-linejoin="round"${op < 1 ? ` opacity="${op}"` : ''}>${out}</g></svg>`;
  }
  // every name the overlay can show, A to Z, with its default short name: the list players rename in Settings
  function names(){
    const all = new Set([...LABELS, ...COURT, ...((DATA && DATA.names) || [])]); all.delete('');
    return [...all].sort((a, b) => a.localeCompare(b)).map(n => ({name: n, short: SHORT[n] || ''}));
  }
  g.NRMapOverlay = {svg, pattern, names, has: seed => !!(DATA && DATA.p[String(seed)])};
})(typeof window !== 'undefined' ? window : this);
