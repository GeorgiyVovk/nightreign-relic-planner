// The map overlay's drawing, shared by its window over the game and the preview in Settings > Overlay > Map.
// For a seed (the map pattern the save keeps): the castle (who holds the courtyard, the basement and roof bosses), the
// field bosses (formidable: red diamonds, minor: orange dots, as the game groups their map icons) and the evergaols,
// on the 1536 x 1536 map, as an SVG that fills its box. The data comes from the game's regulation.bin (tools/gen-map.py).
(function(g){
  const DATA = /*@map-data*/null;
  const COURT = ['Banished Knights', 'Trolls', 'Crucible Knights'];
  const RED = '#ff4d4d', ORANGE = '#ffa632', GOLD = '#ffd75a', PURPLE = '#c98cff', BLUE = '#8fd3ff';
  const esc = s => String(s).replace(/[&<>"]/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
  // what a seed holds: {castle: {court, basement, roof, x, y} | null, night: [Night I's boss, Night II's] ('' unknown), zones,
  // sites: [{k: 'formidable'|'minor'|'evergaol', x, y, name}]}
  function pattern(seed){
    const p = DATA && DATA.p[String(seed)]; if (!p) return null; const N = DATA.names;
    const K = ['', 'formidable', 'minor', 'evergaol'];
    return {
      castle: p.c ? {court: COURT[p.c[0]] || '', basement: N[p.c[1]] || '', roof: N[p.c[2]] || '', x: p.c[3], y: p.c[4]} : null,
      night: p.n ? p.n.map(i => N[i] || '') : ['', ''],
      zones: p.z || null,   // where each night's circle closes: [[x, y] Night I, [x, y] Night II]
      sites: p.s.map(([k, x, y, n]) => ({k: K[k], x, y, name: N[n] || ''})),
    };
  }
  // the SVG: show = {castle, formidable, minor, evergaol, zones, night}; grid draws the 8 x 8 lines, frame a dashed edge (while you move it)
  function svg(seed, show, opt){
    opt = opt || {}; const p = pattern(seed); show = show || {};
    const T = (x, y, t, c, a) => `<text x="${x}" y="${y}" fill="${c}" ${a || ''}>${esc(t)}</text>`;
    let out = '';
    if (opt.grid) for (let i = 1; i < 8; i++) out += `<line x1="${i*192}" y1="0" x2="${i*192}" y2="1536"/><line x1="0" y1="${i*192}" x2="1536" y2="${i*192}"/>`;
    if (opt.grid) out = `<g stroke="rgba(255,255,255,.22)" stroke-width="2">${out}</g>`;
    if (opt.frame) out += `<rect x="3" y="3" width="1530" height="1530" fill="rgba(20,24,40,.25)" stroke="${GOLD}" stroke-width="6" stroke-dasharray="24 16"/>`;
    if (p){
      for (const s of p.sites){
        if (!show[s.k]) continue;
        const {x, y} = s;
        if (s.k === 'formidable') out += `<path d="M${x} ${y-15}L${x+15} ${y}L${x} ${y+15}L${x-15} ${y}Z" fill="${RED}" stroke="#000" stroke-width="3"/>` + T(x + 22, y + 9, s.name, RED);
        else if (s.k === 'minor') out += `<circle cx="${x}" cy="${y}" r="12" fill="${ORANGE}" stroke="#000" stroke-width="3"/>` + T(x + 20, y + 9, s.name, ORANGE);
        else out += `<circle cx="${x}" cy="${y}" r="12" fill="none" stroke="${PURPLE}" stroke-width="5"/>` + T(x + 20, y + 9, s.name || 'Evergaol', PURPLE);
      }
      const c = p.castle;
      if (c && show.castle){
        out += `<rect x="${c.x-15}" y="${c.y-15}" width="30" height="30" fill="none" stroke="${GOLD}" stroke-width="5"/>`;
        [`Castle: ${c.court}`, `Basement: ${c.basement}`, `Roof: ${c.roof}`].forEach((t, i) => { out += T(c.x + 24, c.y - 24 + i * 32, t, GOLD); });
      }
      // each night: where its circle closes (the circle it shrinks to, radius 40) and the night boss waiting there
      if (p.zones) p.zones.forEach(([x, y], i) => {
        if (show.zones) out += `<circle cx="${x}" cy="${y}" r="40" fill="rgba(143,211,255,.22)" stroke="${BLUE}" stroke-width="5" stroke-dasharray="14 9"/>`;
        else if (show.night) out += `<circle cx="${x}" cy="${y}" r="10" fill="${BLUE}" stroke="#000" stroke-width="3"/>`;
        if (show.night || show.zones) out += T(x + (show.zones ? 48 : 18), y + 9, `Night ${i ? 'II' : 'I'}${show.night ? `: ${p.night[i] || '?'}` : ''}`, BLUE);
      });
    }
    // labels: bold, black outline so they read on the map
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1536 1536" preserveAspectRatio="xMidYMid meet" width="100%" height="100%" style="display:block"><g font-family="system-ui,Segoe UI,sans-serif" font-weight="700" font-size="27" paint-order="stroke" stroke="#000" stroke-width="7" stroke-linejoin="round">${out}</g></svg>`;
  }
  g.NRMapOverlay = {svg, pattern, has: seed => !!(DATA && DATA.p[String(seed)])};
})(typeof window !== 'undefined' ? window : this);
