// Builds the planner from src/planner.html into two targets:
//   dist/web  - the website (GitHub Pages): plain page, bundled fonts
//   dist/app  - the desktop app (Tauri): same page plus the bridge that lets it list, read and watch save files
const fs = require('fs');
const path = require('path');
const root = path.join(__dirname, '..');
const pkg = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
// the overlay card's look and logic, shared by the overlay window and the preview in Settings (inlined into the page)
// with the game's damage type, status and Nightlord icons (tools/game-icons) inlined into it as data URIs
const GAME_ICONS = ['Physical', 'Strike', 'Slash', 'Pierce', 'Magic', 'Fire', 'Lightning', 'Holy',
  'Poison', 'Rot', 'Bleed', 'Frost', 'Sleep', 'Madness', 'Blight',
  // the Nightlords' expedition medallions, by Nightlord number (NL0 Gladius … NL9 Straghess)
  ...Array.from({ length: 10 }, (_, i) => 'NL' + i),
  // and the Nightfarers' portraits, by Nightfarer number (NF1 Wylder … NF10 Undertaker)
  ...Array.from({ length: 10 }, (_, i) => 'NF' + (i + 1)),
  // and the relics themselves, standard and deep, by colour: the colour marks on relic cards and filters
  'relR', 'relB', 'relY', 'relG', 'relDR', 'relDB', 'relDY', 'relDG',
  // a vessel's slots, by colour (W: any colour), in the vessel picker
  'urnR', 'urnB', 'urnY', 'urnG', 'urnW',
  // the Deep of Night depth badges, depth 1 … 5
  'dep1', 'dep2', 'dep3', 'dep4', 'dep5',
  // relics with one or two effects look smaller in the game (Delicate, Polished): their own pictures, standard and deep
  ...['1', '2', 'D1', 'D2'].flatMap(k => ['R', 'B', 'Y', 'G'].map(c => 'rel' + k + c)),
  // the named relics' own pictures (a Night of … and its Dark Night share one)
  ...['glassnecklace', 'monoclecase', 'dearsuccessor', 'cleansingtear', 'balance', 'dregs', 'beast', 'demon', 'miasma', 'fathom', 'wise', 'champion', 'baron',
    'witchbrooch', 'vestige', 'braidedcord', 'thirdvolume', 'wylderearring', 'stonestake', 'makeupbrush', 'slatewhetstone', 'silvertear', 'oldportrait',
    'pocketwatch', 'goldensprout', 'goldendew', 'felomen', 'edgeoforder', 'crownmedal', 'crackedbrooch', 'sealingwax', 'bonestone', 'ironcoin', 'clawnecklace',
    'besmirched', 'blessedflowers'].map(k => 'uq' + k)];
const gameImg = Object.fromEntries(GAME_ICONS.map(n => [n, 'data:image/webp;base64,' +
  fs.readFileSync(path.join(root, 'tools', 'game-icons', n.toLowerCase() + '.webp')).toString('base64')]));
const overlayCard = fs.readFileSync(path.join(root, 'tools', 'overlay-card.js'), 'utf8')
  .replace('/*@game-icons*/{}', () => JSON.stringify(gameImg));
if (overlayCard.includes('/*@game-icons*/')) throw new Error('the game icons were not inlined into overlay-card.js');
// the map overlay's drawing, with every map pattern's bosses and castle (tools/data/map-patterns.json, from tools/gen-map.py)
// inlined: shared by the map overlay window and its preview in Settings
// and the game's own damage type and status icons, for the big bases' damage badges
const mapOverlay = fs.readFileSync(path.join(root, 'tools', 'map-overlay.js'), 'utf8')
  .replace('/*@map-data*/null', () => fs.readFileSync(path.join(root, 'tools', 'data', 'map-patterns.json'), 'utf8').trim())
  .replace('/*@game-icons*/{}', () => JSON.stringify(Object.fromEntries(['Physical', 'Magic', 'Fire', 'Lightning', 'Holy', 'Poison', 'Rot', 'Bleed', 'Frost', 'Sleep', 'Madness', 'Blight'].map(n => [n, gameImg[n]]))))
  // the game map's own pictures for the places (tools/game-icons/map*.webp, 64 px tall): [data URI, width]
  .replace('/*@map-icons*/{}', () => JSON.stringify(Object.fromEntries(['fort', 'greatchurch', 'camp', 'ruins', 'trader', 'church', 'rise', 'marsh', 'forge'].map(n => {
    const b = fs.readFileSync(path.join(root, 'tools', 'game-icons', 'map' + n + '.webp'));
    const w = (b.readUInt32LE(21) & 0x3fff) + 1;   // a lossless WebP's width: the low 14 bits after its VP8L signature byte
    return [n, ['data:image/webp;base64,' + b.toString('base64'), w]]; }))));
if (mapOverlay.includes('/*@game-icons*/')) throw new Error('the game icons were not inlined into map-overlay.js');
if (mapOverlay.includes('/*@map-icons*/')) throw new Error('the map icons were not inlined into map-overlay.js');
if (mapOverlay.includes('/*@map-data*/')) throw new Error('the map data was not inlined into map-overlay.js');
const src = fs.readFileSync(path.join(root, 'src', 'planner.html'), 'utf8').replace(/__APP_VERSION__/g, pkg.version)
  .replace('/*@overlay-card*/', () => overlayCard).replace('/*@map-overlay*/', () => mapOverlay)
  .replace('/*@map-features*/null', () => fs.readFileSync(path.join(root, 'tools', 'data', 'map-features.json'), 'utf8').trim());
if (!src.includes('g.NRMapOverlay')) throw new Error('map-overlay.js was not inlined into the page');
if (!src.includes('g.NROverlayCard')) throw new Error('overlay-card.js was not inlined into the page');

const FONTS = [
  ['EB Garamond', '@fontsource/eb-garamond', 'eb-garamond', [400, 500, 600, 700]],
];

function writeFonts(dir) {
  const out = path.join(dir, 'fonts');
  fs.mkdirSync(out, { recursive: true });
  let css = '';
  for (const [family, pkg, stem, weights] of FONTS) {
    for (const w of weights) {
      const file = `${stem}-latin-${w}-normal.woff2`;
      fs.copyFileSync(path.join(root, 'node_modules', pkg, 'files', file), path.join(out, file));
      css += `@font-face{font-family:'${family}';font-style:normal;font-weight:${w};font-display:swap;src:url('${file}') format('woff2')}\n`;
    }
  }
  fs.writeFileSync(path.join(out, 'fonts.css'), css);
}

function page({ csp, extraHead = '', htmlAttrs = '' }) {
  let body = src
    .replace(/<link rel="preconnect"[^>]*>\n?/g, '')
    .replace(/<link rel="stylesheet" href="https:\/\/fonts\.googleapis\.com[^>]*>\n?/, '<link rel="stylesheet" href="fonts/fonts.css">\n');
  if (/fonts\.googleapis/.test(body)) throw new Error('Google Fonts link left in the page');
  const i = body.indexOf('</style>') + '</style>'.length;
  return `<!doctype html>
<html lang="en"${htmlAttrs}>
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
${csp ? `<meta http-equiv="Content-Security-Policy" content="${csp}">\n` : ''}${extraHead}${body.slice(0, i)}
<style>body{margin:0}img{max-width:100%}</style>
</head>
<body>
${body.slice(i)}
</body>
</html>
`;
}

function build(name, html, extra = {}) {
  const dir = path.join(root, 'dist', name);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  writeFonts(dir);
  fs.writeFileSync(path.join(dir, 'index.html'), html);
  for (const [file, from] of Object.entries(extra)) fs.copyFileSync(from, path.join(dir, file));
  console.log(`dist/${name}/index.html`, html.length, 'bytes');
}

const CSP = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; font-src 'self'; img-src 'self' data:";
build('web', page({ csp: CSP + "; connect-src 'self'" }), { '.nojekyll': path.join(root, 'tools', 'nojekyll') });
build('app', page({ extraHead: '<script src="app-bridge.js"></script>\n', htmlAttrs: ' data-theme="dark"' }), {
  'app-bridge.js': path.join(root, 'tools', 'app-bridge.js'),
  'overlay.html': path.join(root, 'tools', 'overlay.html'),   // the timer window over the game
  'map-overlay.html': path.join(root, 'tools', 'map-overlay.html'),   // the map overlay window over the game's map
  'move-hint.html': path.join(root, 'tools', 'move-hint.html'),   // the Move bar at the top of the screen
  'obs.html': path.join(root, 'tools', 'obs.html'),   // the OBS page the app serves on 127.0.0.1
});
fs.writeFileSync(path.join(root, 'dist', 'app', 'map-overlay.js'), mapOverlay);   // its drawing, map data inlined
fs.writeFileSync(path.join(root, 'dist', 'app', 'overlay-card.js'), overlayCard);   // the card for the overlay window, icons inlined
