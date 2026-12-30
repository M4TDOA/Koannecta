'use strict';
const T = window.__TAURI__, $ = (s, e = document) => e.querySelector(s);
/** The app inside its window, or the demo server when opened in a browser. */
const call = T ? (cmd, args = {}) => T.core.invoke('call', { cmd, args })
  : async (cmd, args = {}) => { const r = await (await fetch('/call', { method: 'POST', body: JSON.stringify({ cmd, args }) })).json(); if ('error' in r) throw r.error; return r.ok; };
const h = (tag, props = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else if (k in e && k !== 'list' && typeof v !== 'string') e[k] = v; else if (v != null && v !== false) e.setAttribute(k, v);
  e.append(...kids.flat(9).filter(k => k != null && k !== false)); return e;
};
const icon = c => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.setAttribute('viewBox', '0 0 256 256'); s.setAttribute('aria-hidden', 'true'); s.innerHTML = '<use href="#koala"/>'; return s; };

let S = { devices: [], profiles: [], prefs: {}, lighting: {} }, tab = 'devices', key = null, busy = 0, holding = false, padLoop = 0, ready = false;
const TABS = [['devices', 'Devices'], ['lights', 'Lighting'], ['profiles', 'Profiles'], ['apps', 'Apps'], ['drivers', 'Drivers'], ['settings', 'Settings']];
const KIND = { mouse: 'Mouse', keyboard: 'Keyboard', headset: 'Headset', controller: 'Controller', display: 'Display', lighting: 'Light', receiver: 'Receiver', pointer: 'Every mouse', typing: 'Every keyboard', board: 'Lights', other: 'Device' };
const dev = k => S.devices.find(d => d.key === k);
let toastOff; const toast = m => { const t = $('#toast'); t.textContent = m; t.classList.add('on'); clearTimeout(toastOff); toastOff = setTimeout(() => t.classList.remove('on'), 3500); };
const attempt = async (f, ok) => { try { const r = await f(); if (ok) toast(ok); return r; } catch (e) { toast(String(e)); } };

async function refresh() {
  S = await call('state'); ready = true;
  if (!dev(key) || dev(key).kind === 'lighting' || has('hidden', key)) key = (list()[0] || {}).key || null;
  applyPrefs(); chrome(); if (!holding && !document.activeElement?.closest?.('#page input:not([type=checkbox]), #page select')) await page();
}
const pref = k => S.prefs[k], save = p => attempt(() => call('prefs', { prefs: p })).then(refresh), has = (k, x) => (pref(k) || []).includes(x);
const flip = (k, x) => save({ [k]: has(k, x) ? pref(k).filter(i => i !== x) : [...(pref(k) || []), x] });
/** Devices in the order of the sidebar: favorites, then things that can be changed. Removed ones are left out. */
function list() {
  const rank = d => (has('favorites', d.key) ? 0 : 100) + (d.via || d.lights?.length ? 0 : 50) + ['mouse', 'keyboard', 'headset', 'controller', 'board', 'receiver', 'other', 'display', 'pointer', 'typing'].indexOf(d.kind);
  return S.devices.filter(d => d.kind !== 'lighting' && !has('hidden', d.key)).sort((a, b) => isWindows(a) - isWindows(b) || rank(a) - rank(b));
}
const isWindows = d => ['display', 'pointer', 'typing'].includes(d.kind);

const THEMES = [['auto', 'Same as Windows'], ['dark', 'Eucalyptus'], ['light', 'Daylight'], ['black', 'Black'], ['midnight', 'Midnight'], ['ocean', 'Ocean'], ['grape', 'Grape'], ['ember', 'Ember'], ['coffee', 'Coffee'], ['arcade', 'Arcade'], ['sakura', 'Sakura'], ['sand', 'Sand'], ['frost', 'Frost'], ['contrast', 'High contrast']];
function applyPrefs() {
  const t = THEMES.some(x => x[0] === S.prefs.theme) ? S.prefs.theme : 'auto';
  document.documentElement.dataset.theme = t === 'auto' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : t;
}
matchMedia('(prefers-color-scheme: light)').addEventListener('change', applyPrefs);

function chrome() {
  $('#tabs').replaceChildren(...TABS.map(([id, n]) => h('button', { 'aria-current': tab === id ? 'page' : null, onclick: () => go(id) }, n)));
  const p = $('#profile select');
  p.replaceChildren(...S.profiles.map(x => h('option', { value: String(x.id) }, x.name))); p.value = String(S.current);
  $('#profile').hidden = S.profiles.length < 2;
  const item = d => { const here = tab === 'devices' && !adding && key === d.key; return h('li', { class: 'twig-row' + (d.via || d.lights?.length ? '' : ' bare') + (here ? ' here' : '') }, h('button', { class: 'twig', 'aria-current': here ? 'true' : null, onclick: () => { key = d.key; go('devices'); } },
    h('b', {}, d.name), h('small', {}, [d.brand !== 'Windows' && d.brand, KIND[d.kind], d.battery && d.battery.level + '%'].filter(Boolean).join(', ')))); };
  const all = list(), part = (n, l) => l.length ? [h('li', { class: 'head' }, h('h2', {}, n)), l.map(item)] : [];
  const gone = (pref('hidden') || []).filter(dev).length;
  $('#side').replaceChildren(...[h('ul', { class: 'trunk' }, part('Favorites', all.filter(d => has('favorites', d.key))), part('Connected', all.filter(d => !isWindows(d) && !has('favorites', d.key))), part('Displays and Windows', all.filter(d => isWindows(d) && !has('favorites', d.key)))),
    h('div', { class: 'foot' }, S.busy && h('p', { role: 'status', id: 'busy' }, `${S.busy.what}${S.busy.at ? `, ${S.busy.at}%` : ''}`), h('button', { class: 'btn', onclick: addDevice }, gone ? `Add devices (${gone} removed)` : 'Add devices'))].filter(Boolean));
  $('#side').hidden = tab !== 'devices'; tree();
}
/** The trunk, its branches and the leaves are one drawing behind the list, so there are no seams. The way to the open device is lit. */
let litTo = 0; const resized = new ResizeObserver(() => tree());
const LEAF = `<path class="up" d="M0 0C1-9 10-15 26-13 24-3 13 5 0 0z"/><path class="low" d="M0 0C9-3 18-7 26-13 24-3 13 5 0 0z"/><path class="vein" d="M0 0C8-2.600 16-6.500 23-11.300M6.500-2.300 8.500-7.800M12-4.700 14.800-10M17-7.300 19.800-11.300M9.500-3.400 14.500-1.600M14.500-5.900 19.500-4.600"/>`;
/** One leaf on its own, in the color of a light. Without a color it is only an outline. */
const leaf = (color, on) => { const t = document.createElement('template'); t.innerHTML = `<svg class="leaf${color || on ? ' on' : ' bare'}" viewBox="-2 -15 30 21" aria-hidden="true">${LEAF}</svg>`; const s = t.content.firstChild; if (color) s.style.setProperty('--c', color); return s; };
function tree() {
  const ul = $('.trunk'); if (!ul || !ul.offsetParent) return;
  const rows = [...ul.querySelectorAll('.twig-row')]; if (!rows.length) return;
  $('.tree', ul)?.remove(); resized.disconnect(); resized.observe(ul);
  const y = r => r.offsetTop + 25, top = 14, last = rows.at(-1), here = rows.find(r => r.classList.contains('here'));
  // A branch leaves the trunk at full width and narrows into the stem of its leaf. `w` is half the width of the trunk.
  const limb = (r, w) => `M${4 - w} ${y(r) - 26}V${y(r) - 20}C${4 - w} ${y(r) - 5} 11 ${y(r) + 2.5} 25 ${y(r) - 1}L25 ${y(r) - 2}C13 ${y(r) - 1} ${4 + w} ${y(r) - 8} ${4 + w} ${y(r) - 20}V${y(r) - 26}z`;
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.setAttribute('class', 'tree'); s.setAttribute('aria-hidden', 'true'); s.setAttribute('width', 52); s.setAttribute('height', ul.offsetHeight);
  s.innerHTML = `<path class="wood" d="M4 ${top}V${y(last) - 23}"/><path class="limb" d="${rows.map(r => limb(r, 2.5)).join('')}"/>` + (here ? `<path class="wood lit" d="M4 ${top}V${y(here) - 23}"/><path class="limb lit" d="${limb(here, 2.8)}"/>` : '') + rows.map(r => `<g class="leaf${r.classList.contains('bare') ? ' bare' : ''}${r === here ? ' on' : ''}" transform="translate(22 ${y(r)})">${LEAF}</g>`).join('');
  ul.prepend(s);
  // The light grows from the last leaf to the new one.
  const lit = $('.wood.lit', s), n = lit ? lit.getTotalLength() : 0;
  if (n > litTo && litTo && !matchMedia('(prefers-reduced-motion: reduce)').matches) lit.animate([{ strokeDasharray: `${litTo} ${n}` }, { strokeDasharray: `${n} ${n}` }], { duration: 260, easing: 'ease-out' });
  litTo = n;
}
document.fonts.ready.then(tree);
let adding = false; const addDevice = () => { adding = true; tab = 'devices'; chrome(); page(); };
$('#profile select').addEventListener('change', e => attempt(() => call('profile_use', { id: +e.target.value })).then(refresh));
const go = id => { tab = id; adding = false; chrome(); page().then(() => { $('#page').scrollTop = 0; $('#page').focus({ preventScroll: true }); }); };

async function page() {
  const mine = ++busy; cancelAnimationFrame(padLoop);
  const out = await ({ devices: devicePage, lights: lightsPage, profiles: profilesPage, apps: appsPage, drivers: driversPage, settings: settingsPage })[tab]();
  if (mine !== busy) return;
  const top = $('#page').scrollTop; $('#page').replaceChildren(...[out].flat(9).filter(Boolean)); $('#page').scrollTop = top;
}

// ---- Devices ----
let known = null, find = { q: '', kind: '' };
const LEVEL = { S: 'Can be adjusted', H: 'Can be adjusted', L: 'Lighting on many models', R: 'Recognized only' };
const ONE = { mouse: 'Mouse', keyboard: 'Keyboard', headset: 'Headset', controller: 'Controller', keypad: 'Keypad', tablet: 'Drawing tablet', webcam: 'Webcam', microphone: 'Microphone', speaker: 'Speaker', receiver: 'Receiver', presenter: 'Presenter', dock: 'Dock', cooling: 'Cooling', memory: 'Memory', accessory: 'Accessory' };
const CAN = { 'Logitech mouse': 'DPI, polling rate, scrolling and battery', 'Logitech keyboard': 'Function keys, key locks, brightness and battery', 'Razer mouse': 'DPI stages, polling rate, lights and battery', 'SteelSeries mouse': 'DPI, polling rate, button actions and light colors', 'ASUS mouse': 'DPI, polling rate, button actions and lights', 'GameSir controller': 'Button actions, sticks, triggers, vibration and charging dock' };
/** What the app can do with a listed device, and the next step. */
function about(b, e, d) {
  const [kind, level] = e, like = { mouse: ['windows:pointer', 'Pointer speed and scrolling'], keyboard: ['windows:typing', 'Typing settings'] }[kind];
  const can = level === 'S' ? (CAN[`${b} ${kind}`] || (b === 'Razer' ? 'Light effects, brightness and gaming mode' : 'Light brightness, effect, speed and color')) + ', as far as this model has them.' : level === 'H' ? 'Sidetone, battery and equalizer presets, as far as this model has them.' : level === 'L' ? 'Light colors and effects, if the lighting engine supports this model.' : 'Koannecta knows this device by name, but cannot change its own settings yet.';
  return h('div', { class: 'more' }, h('p', {}, can), !d && level !== 'R' && h('p', { class: 'hint' }, level === 'L' ? 'Connect it, then open Lighting.' : 'Connect it by USB, or turn it on with its receiver. It then appears in the list on the left, with its settings.'),
    h('div', { class: 'acts' }, d && h('button', { class: 'btn go', onclick: () => { key = d.key; has('hidden', d.key) ? flip('hidden', d.key).then(() => { key = d.key; go('devices'); }) : go('devices'); } }, 'Open its settings'), !d && level !== 'L' && h('button', { class: 'btn', onclick: search }, 'Search for it'), level === 'L' && h('button', { class: 'btn', onclick: () => go('lights') }, 'Open Lighting'),
      like && dev(like[0]) && h('button', { class: 'btn', onclick: () => { key = like[0]; go('devices'); } }, like[1]), level === 'R' && h('button', { class: 'btn', onclick: () => report(d, `${b} ${e[2]}`) }, 'Request support')));
}
async function search(e) { const b = e.currentTarget, t = b.textContent, n = S.devices.length; b.disabled = true; b.textContent = 'Searching'; await attempt(() => call('scan')); b.disabled = false; b.textContent = t; await refresh(); const m = S.devices.length - n; toast(m > 0 ? `${m} new found.` : 'No new devices found.'); }
const PLURAL = { mouse: 'Mice', keyboard: 'Keyboards', headset: 'Headsets', controller: 'Controllers', keypad: 'Keypads', tablet: 'Drawing tablets', webcam: 'Webcams', microphone: 'Microphones', speaker: 'Speakers', receiver: 'Receivers', presenter: 'Presenters', dock: 'Docks', cooling: 'Cooling and fans', memory: 'Memory', accessory: 'Accessories' };
function knownList() {
  const box = h('div', { class: 'known' });
  const line = (b, e, only) => {
    const d = S.devices.find(d => d.kind !== 'lighting' && ((d.vid && e[3].includes(d.vid * 65536 + d.pid)) || d.name.toLowerCase() === e[2].toLowerCase()));
    const row = h('details', { class: 'dev' }, h('summary', {}, h('div', {}, h('b', {}, e[2]), h('small', {}, [!only && b, ONE[e[0]]].filter(Boolean).join(', '))), h('span', { class: 'hint' + (d ? ' good' : '') }, d ? 'Connected' : LEVEL[e[1]])));
    row.addEventListener('toggle', () => { if (row.open && row.children.length === 1) row.append(about(b, e, d)); }); return row;
  };
  const fill = () => {
    if (!known) return box.replaceChildren(h('p', { class: 'hint' }, 'Loading the list'));
    const words = find.q.toLowerCase().split(/\s+/).filter(Boolean), hit = [];
    for (const [b, l] of Object.entries(known)) { const m = l.filter(e => (!find.kind || e[0] === find.kind) && words.every(w => (b + ' ' + e[2]).toLowerCase().includes(w))); if (m.length) hit.push([b, m]); }
    const n = hit.reduce((a, x) => a + x[1].length, 0);
    box.replaceChildren(h('p', { class: 'hint', role: 'status' }, n ? `${n.toLocaleString('en')} devices from ${hit.length} brand${hit.length > 1 ? 's' : ''}` : 'Not in the list. Connect it anyway, since many devices work without being listed.'),
      ...(words.length && n <= 60 ? [h('div', { class: 'card' }, hit.flatMap(([b, m]) => m.map(e => line(b, e))))] : hit.map(([b, m]) => { const d = h('details', { class: 'maker' }, h('summary', {}, b, h('span', { class: 'hint' }, String(m.length)))); d.addEventListener('toggle', () => { if (d.open && d.children.length === 1) d.append(h('div', { class: 'card' }, m.map(e => line(b, e, true)))); }); return d; })));
  };
  if (!known) call('catalog').then(c => { known = c; fill(); }).catch(() => {});
  fill();
  return [h('h3', {}, 'Known devices'), h('p', { class: 'hint', style: 'margin-bottom:10px' }, 'Select a device to see what Koannecta can do with it.'), h('div', { class: 'acts', style: 'margin-bottom:10px' }, h('input', { type: 'text', class: 'find', placeholder: 'Search brand or model', value: find.q, 'aria-label': 'Search known devices', oninput: e => { find.q = e.target.value; fill(); } }), h('select', { 'aria-label': 'Type of device', onchange: e => { find.kind = e.target.value; fill(); } }, h('option', { value: '' }, 'Every type'), Object.entries(PLURAL).map(([v, n]) => h('option', { value: v, selected: v === find.kind }, n)))), box];
}
/** What each device last reported. */
const shown = {}, read = async k => shown[k] = await call('read', { key: k }).catch(() => []);
function addPage() {
  const gone = (pref('hidden') || []).map(dev).filter(Boolean);
  return [h('h1', {}, 'Add devices'), h('p', { class: 'sub' }, 'New devices appear by themselves. Search again if one is missing, or bring back one you removed.'),
    h('div', { class: 'acts' }, h('button', { class: 'btn go', onclick: search }, 'Search for devices')),
    h('h3', {}, 'Removed from the list'), gone.length ? h('div', { class: 'card' }, gone.map(d => h('div', { class: 'line' }, h('div', {}, h('b', {}, d.name), h('small', {}, [d.brand, KIND[d.kind]].filter(Boolean).join(', '))), h('button', { class: 'btn', onclick: () => flip('hidden', d.key) }, 'Add back')))) : h('p', { class: 'hint' }, 'Nothing has been removed.'), knownList()];
}
const STAR = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l2.7 5.8 6.300.800-4.600 4.400 1.200 6.300L12 17.200 6.400 20.300l1.200-6.300L3 9.600l6.300-.800z"/></svg>';
const star = (on, f, label) => { const b = h('button', { class: 'btn star', 'aria-pressed': String(on), onclick: f }, label ?? 'Favorite'); b.insertAdjacentHTML('afterbegin', STAR); if (label === '') b.setAttribute('aria-label', 'Favorite'); return b; };
async function devicePage() {
  if (adding) return addPage();
  const d = dev(key);
  if (!d) return h('div', { class: 'empty' }, icon(), h('h1', {}, ready ? 'No devices found' : 'Looking for devices'), ready && h('p', { class: 'hint' }, 'Connect a device by USB or turn on a wireless one.'), ready && h('button', { class: 'btn', onclick: () => call('scan').then(refresh) }, 'Search again'));
  const own = await read(d.key), lights = await Promise.all((d.lights || []).map(async k => [k, await read(k)]));
  const b = d.battery, head = [h('div', { class: 'title' }, h('h1', {}, d.name), star(has('favorites', d.key), () => flip('favorites', d.key)), h('button', { class: 'btn quiet', onclick: async () => { const k = d.key; key = null; await flip('hidden', k); toast(`${d.name} removed from the list. Bring it back with Add devices.`); } }, 'Remove from list')), h('p', { class: 'sub' }, d.brand && h('span', {}, d.brand), h('span', {}, KIND[d.kind]), b && h('span', { class: b.level <= 15 && !b.charging ? 'low' : '' }, `Battery ${b.level}%${b.charging ? ', charging' : ''}`), d.firmware && h('span', {}, 'Firmware ' + d.firmware), d.kind !== 'display' && d.note && d.via && h('span', {}, d.note)), d.rival && rival(d.rival)];
  const body = [groups(d.key, own), own.some(s => s.id.startsWith('effect')) ? [] : lights.map(([k, s]) => groups(k, s))].flat();
  if (own.length && own.every(s => !s.readable)) body.unshift(h('p', { class: 'hint' }, d.kind === 'headset' ? 'This headset cannot report its settings. The values shown are the last ones set here.' : 'This device cannot report its settings. The values shown are the last ones set here, or the factory settings.'));
  if (d.kind === 'controller') body.push(tester());
  if (d.kind === 'display' && d.note) body.push(h('p', { class: 'hint' }, d.note));
  if (!own.length && !lights.length && d.kind !== 'display') body.push(nothing(d));
  else if (!isWindows(d)) body.push(h('p', { class: 'acts', style: 'margin-top:24px' }, h('button', { class: 'btn quiet', style: 'padding-left:0', onclick: () => report(d) }, 'Report a problem with this device')));
  return [head, body];
}
function nothing(d) {
  const like = { mouse: 'windows:pointer', keyboard: 'windows:typing' }[d.kind];
  const text = d.note || (d.kind === 'receiver' ? 'This is a wireless receiver. Turn on the device that belongs to it.' : d.kind === 'controller' ? 'Windows recognizes this controller. Its settings cannot be changed here yet.' : 'Koannecta recognizes this device but cannot change its own settings yet.');
  return h('div', { class: 'note', style: d.kind === 'controller' ? 'margin-top:18px' : '' }, h('p', {}, text),
    !S.lighting.running && d.kind !== 'controller' && h('p', { class: 'hint' }, 'If it has lights, the lighting engine may support them.'),
    h('div', { class: 'acts' }, d.note && h('button', { class: 'btn', onclick: () => call('scan').then(refresh) }, 'Search again'), !S.lighting.running && d.kind !== 'controller' && h('button', { class: 'btn', onclick: () => go('lights') }, 'Set up lighting'), like && dev(like) && h('button', { class: 'btn', onclick: () => { key = like; go('devices'); } }, 'Windows settings'), h('button', { class: 'btn', onclick: () => report(d) }, 'Request support')));
}
/** Opens the form on GitHub, already filled in. The clipboard holds the details in full, in case the form had no room for all of them. */
async function report(d, about) {
  const r = await attempt(() => call('report_open', { key: d?.key, about })); if (!r) return;
  try { await navigator.clipboard.writeText(r.details); } catch {}
  toast('The report is filled in. Add what happened, then submit it on GitHub.');
}
/** Two programs on one device keep undoing each other, so say which one it is and offer a way out. */
const rival = r => h('div', { class: 'warn', role: 'note' }, h('p', {}, pref('conflict') === 'pause' ? `${r.name} is running, so Koannecta leaves this device alone.` : `${r.name} is also controlling this device and can change your settings back.`), h('div', { class: 'acts' }, h('button', { class: 'btn go', onclick: e => closeApp(r, e.currentTarget) }, `Close ${r.name}`), h('button', { class: 'btn', onclick: () => go('apps') }, 'More options')));
async function closeApp(r, b) { b.disabled = true; await attempt(() => call('software_close', { id: r.id }), `${r.name} is closed.`); refresh(); }
const ORDER = ['Sensor', 'Main buttons', 'Pointer', 'Picture', 'Buttons', 'Sticks', 'Triggers', 'Vibration', 'Wheel', 'Keys', 'Repeat', 'Shortcuts', 'Microphone', 'Sound', 'Color balance', 'Lighting', 'Zones', 'Power'];
function groups(k, settings) {
  const all = [...new Set([...ORDER, ...settings.map(s => s.group)])].filter(g => g !== 'Headers');
  return all.filter(g => settings.some(s => s.group === g)).map(g => h('section', {}, h('h3', {}, g), h('div', { class: 'card' }, settings.filter(s => s.group === g).map(s => row(k, s)))));
}
function row(k, s) {
  const id = 's-' + (k + s.id).replace(/\W/g, '_'), err = h('p', { class: 'err', role: 'alert', hidden: true });
  const wide = s.type === 'stages' || s.type === 'buttons' || (s.type === 'choice' && s.options.length > 5 && s.options.every(o => /Hz$/.test(o.label)));
  const send = async value => {
    try {
      err.hidden = true;
      const shape = l => JSON.stringify((l || []).filter(x => x.id !== s.id).map(x => [x.id, x.value, x.max])), before = shape(shown[k]);
      const after = shown[k] = await call('set', { key: k, id: s.id, value });
      // Changing one setting can change others, such as the options of an effect, and a device may round a value.
      if (!holding && (shape(after) !== before || JSON.stringify(after.find(x => x.id === s.id)?.value) !== JSON.stringify(value))) page();
    } catch (e) { err.textContent = String(e); err.hidden = false; }
  };
  return h('div', { class: 'row' + (wide ? ' wide' : '') }, h('div', {}, h('div', { class: 'name', id }, s.label), s.help && h('p', { class: 'help' }, s.help)), h('div', { class: 'ctl' }, CTL[s.type](s, send, id)), err);
}
const fill = e => e.style.setProperty('--at', (e.value - e.min) / (e.max - e.min || 1) * 100 + '%');
const hold = e => { e.addEventListener('pointerdown', () => holding = true); for (const x of ['pointerup', 'pointercancel']) e.addEventListener(x, () => holding = false); return e; };
const CTL = {
  toggle: (s, send, id) => h('input', { type: 'checkbox', class: 'switch', role: 'switch', checked: s.value, 'aria-labelledby': id, onchange: e => send(e.target.checked) }),
  range(s, send, id) {
    // DPI covers a huge span, so its slider moves in steps that feel even.
    const log = s.unit === 'DPI', to = v => log ? Math.log(v) : v, from = v => { v = log ? Math.exp(v) : v; return Math.min(s.max, Math.max(s.min, s.min + Math.round((v - s.min) / s.step) * s.step)); };
    const n = h('input', { type: 'number', min: s.min, max: s.max, step: s.step, value: s.value, 'aria-labelledby': id, onchange: e => { const v = from(+e.target.value ? to(+e.target.value) : to(s.min)); n.value = v; r.value = to(v); fill(r); send(v); } });
    const r = hold(h('input', { type: 'range', min: String(to(s.min)), max: String(to(s.max)), step: log ? '0.005' : String(s.step), 'aria-labelledby': id, oninput: () => { n.value = from(+r.value); fill(r); }, onchange: () => { holding = false; send(from(+r.value)); } }));
    r.value = to(s.value); fill(r); return [r, n, h('span', { class: 'unit' }, s.unit)];
  },
  choice(s, send, id) {
    if ((s.options.length <= 4 && s.options.map(o => o.label).join('').length < 34) || s.options.every(o => /Hz$/.test(o.label))) {
      const seg = h('div', { class: 'seg', role: 'group', 'aria-labelledby': id }, s.options.map(o => h('button', { 'aria-pressed': String(o.value === s.value), onclick: e => { for (const b of seg.children) b.setAttribute('aria-pressed', String(b === e.currentTarget)); send(o.value); } }, o.label))); return seg;
    }
    return h('select', { 'aria-labelledby': id, onchange: e => send(s.options[e.target.selectedIndex].value) }, s.options.map(o => h('option', { selected: o.value === s.value }, o.label)));
  },
  color(s, send, id) {
    let wait; const go = v => { clearTimeout(wait); wait = setTimeout(() => send(v), 120); };
    const c = h('input', { type: 'color', value: s.value, 'aria-labelledby': id, oninput: () => { holding = true; t.value = c.value; go(c.value); }, onchange: () => { holding = false; go(c.value); } });
    const t = h('input', { type: 'text', class: 'hex', value: s.value, maxLength: 7, spellcheck: false, 'aria-label': s.label + ', as a code', onchange: () => { const m = t.value.trim().match(/^#?([0-9a-f]{6})$/i); if (!m) { t.value = c.value; return; } c.value = t.value = '#' + m[1].toLowerCase(); send(c.value); } });
    return [t, c];
  },
  stages(s, send) {
    const v = structuredClone(s.value), top = Math.max(s.max > 26000 ? 26000 : s.max, ...v.stages), L = Math.log(s.min), H = Math.log(top);
    const at = d => (Math.log(d) - L) / (H - L) * 100, snap = d => Math.min(s.max, Math.max(s.min, Math.round(d / s.step) * s.step));
    const root = h('div', { class: 'dpi' });
    const draw = () => {
      const scale = h('div', { class: 'scale' }, v.stages.map((d, i) => { const k = h('button', { class: 'knob' + (i === v.active ? ' on' : ''), style: `left:${at(d)}%`, 'aria-label': `Stage ${i + 1}, ${d} DPI. Use the arrow keys to change it.`,
        onkeydown: e => { const m = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1 }[e.key]; if (!m) return; e.preventDefault(); v.stages[i] = snap(v.stages[i] + m * s.step); draw(); root.querySelectorAll('.knob')[i].focus(); clearTimeout(root.t); root.t = setTimeout(() => send(v), 400); },
        onpointerdown: e => { holding = true; k.setPointerCapture(e.pointerId); const box = scale.getBoundingClientRect(), x0 = e.clientX; let moved = false;
          k.onpointermove = m => { if (!moved && Math.abs(m.clientX - x0) < 4) return; moved = true; const p = Math.min(1, Math.max(0, (m.clientX - box.left) / box.width)), raw = Math.exp(L + p * (H - L)); v.stages[i] = snap(raw > 1000 ? Math.round(raw / 100) * 100 : raw); k.style.left = at(v.stages[i]) + '%'; root.querySelectorAll('.stage input')[i].value = v.stages[i]; };
          k.onpointerup = k.onpointercancel = () => { k.onpointermove = k.onpointerup = null; holding = false; if (!moved) v.active = i; draw(); send(v); }; } }, String(i + 1)); return k; }));
      root.replaceChildren(scale, h('div', { class: 'ticks', 'aria-hidden': 'true' }, [400, 800, 1600, 3200, 6400, 12800, 25600].filter(t => t > s.min && t <= top).map(t => h('span', { style: `left:${at(t)}%` }, String(t)))),
        h('div', { class: 'stages' }, v.stages.map((d, i) => h('div', { class: 'stage' + (i === v.active ? ' on' : '') }, h('button', { 'aria-pressed': String(i === v.active), onclick: () => { v.active = i; draw(); send(v); } }, i === v.active ? `Stage ${i + 1}, in use` : `Stage ${i + 1}`),
          h('div', { class: 'pair' }, h('input', { type: 'number', min: s.min, max: s.max, step: s.step, value: d, 'aria-label': `DPI for stage ${i + 1}`, onchange: e => { v.stages[i] = snap(+e.target.value || s.min); draw(); send(v); } }),
            v.stages.length > 1 && h('button', { class: 'btn quiet', 'aria-label': `Remove stage ${i + 1}`, title: 'Remove', onclick: () => { v.stages.splice(i, 1); if (v.active >= i) v.active = Math.max(0, v.active - 1); draw(); send(v); } }, '×')))),
          v.stages.length < s.max_count && h('button', { class: 'btn', onclick: () => { v.stages.push(snap(Math.min(s.max, Math.max(...v.stages) * 2))); draw(); send(v); } }, 'Add stage')));
    };
    draw(); return root;
  },
  buttons(s, send) {
    const v = { ...s.value };
    return h('div', { class: 'keys' }, s.buttons.map(b => { const now = v[b.value] ?? ''; return h('label', {}, b.label, h('select', { onchange: e => { if (e.target.value) v[b.value] = e.target.value; else delete v[b.value]; send(v); } }, h('option', { value: '' }, 'Default'), now && !s.actions.some(([, a]) => a.some(o => o.value === now)) && h('option', { value: now, selected: true }, 'Set in another app'), s.actions.map(([g, a]) => h('optgroup', { label: g }, a.map(o => h('option', { value: o.value, selected: o.value === now }, o.label)))))); }));
  },
};
function tester() {
  const root = h('div', { class: 'card pad' }), names = ['A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'View', 'Menu', 'LS', 'RS', '↑', '↓', '←', '→', 'Home'];
  const sticks = [0, 1].map(() => h('div', { class: 'stick' })), btns = names.map(n => h('span', {}, n)), txt = h('p', { class: 'hint' }, 'Press any button on the controller to start the test.');
  root.append(...sticks, h('div', { class: 'btns' }, btns), h('div', { style: 'flex-basis:100%;display:grid;gap:12px;justify-items:start' }, txt, h('button', { class: 'btn', onclick: () => { const p = [...navigator.getGamepads()].find(Boolean); if (!p?.vibrationActuator) return toast('No controller with vibration has been detected yet.'); p.vibrationActuator.playEffect('dual-rumble', { duration: 500, strongMagnitude: 1, weakMagnitude: 1 }).catch(() => {}); } }, 'Test vibration')));
  const loop = () => { const p = [...navigator.getGamepads()].find(Boolean);
    if (p) { sticks.forEach((s, i) => { s.style.setProperty('--x', p.axes[i * 2] || 0); s.style.setProperty('--y', p.axes[i * 2 + 1] || 0); }); btns.forEach((b, i) => { const x = p.buttons[i]; b.style.setProperty('--v', x ? x.value : 0); b.classList.toggle('down', !!x?.pressed); });
      txt.textContent = `Left stick ${p.axes[0].toFixed(3)}, ${p.axes[1].toFixed(3)}. Right stick ${(p.axes[2] || 0).toFixed(3)}, ${(p.axes[3] || 0).toFixed(3)}. Values other than 0 with the sticks released are drift.`; }
    padLoop = requestAnimationFrame(loop); };
  padLoop = requestAnimationFrame(loop); return h('section', {}, h('h3', {}, 'Test'), root);
}

// ---- Lighting ----
let opened = null;
async function lightsPage() {
  const all = S.devices.filter(d => d.kind === 'lighting');
  const head = [h('h1', {}, 'Lighting'), h('p', { class: 'sub' }, all.length ? 'Set every light at once, or select one to change its effect.' : 'Lights on motherboards, memory, graphics cards, fans, keyboards and more.')];
  if (!S.lighting.running) return [head, setup()];
  if (!all.length) return [head, h('div', { class: 'note' }, h('p', {}, 'The lighting engine is running but found no lights it supports.'), admin())];
  if (opened && !dev(opened)) opened = null;
  const one = opened && dev(opened);
  if (one) return [h('button', { class: 'btn quiet', style: 'padding-left:0', onclick: () => { opened = null; page(); } }, '← All lights'), h('h1', {}, one.name), h('p', { class: 'sub' }, one.brand, h('span', {}, one.note[0].toUpperCase() + one.note.slice(1))), ...(s => [headers(one, s), groups(one.key, s.filter(x => !headersOf(s).some(z => x.id === 'zone' + z.i)))])(await read(one.key))];
  const state = await Promise.all(all.map(d => read(d.key)));
  const pick = h('input', { type: 'color', value: state.map(s => s.find(x => x.id === 'color')?.value).find(Boolean) || '#7fcb9b', 'aria-label': 'Color for all lights' });
  const every = c => attempt(async () => { const n = await call('light_all', { color: c }); toast(c === '#000000' ? `${n} lights turned off.` : `Color set on ${n} lights.`); page(); });
  return [head, h('div', { class: 'card all' }, h('span', { class: 'name' }, 'All lights'), pick, h('button', { class: 'btn go', onclick: () => every(pick.value) }, 'Apply to all'), h('button', { class: 'btn', onclick: () => every('#000000') }, 'Turn all off')),
    h('div', { class: 'card' }, all.map((d, i) => { const g = id => state[i].find(x => x.id === id)?.value; return h('button', { class: 'lamp', onclick: () => { opened = d.key; page(); } }, leaf(g('color')), h('span', {}, h('b', {}, d.name), h('small', {}, d.note[0].toUpperCase() + d.note.slice(1))), h('span', { class: 'hint' }, g('mode') || '')); }), all.flatMap((d, i) => headersOf(state[i]).filter(x => x.color).map(x => h('button', { class: 'lamp', onclick: () => { opened = d.key; page(); } }, leaf(x.color.value), h('span', {}, h('b', {}, named(d.key, x.i) || x.port), h('small', {}, `${named(d.key, x.i) ? x.port + ' on ' : 'On '}${d.name}`)), h('span', { class: 'hint' }, named(d.key, x.i) ? '' : 'Not named yet'))))), h('h3', {}, 'Missing a light?'), admin()];
}
/** What is plugged into a header is only known to the person, so they name it. */
const PLUGGED = ['Fans', 'AIO pump', 'Fans and AIO pump', 'LED strip', 'Case lights', 'Other'];
const named = (k, i) => (pref('headers') || {})[k]?.[i];
const headersOf = s => s.filter(x => x.id.startsWith('size')).map(x => ({ i: x.id.slice(4), port: x.label.replace(/^Aura /, ''), leds: x.value, max: x.max, min: x.min, color: s.find(z => z.id === 'zone' + x.id.slice(4)) }));
function headers(d, s) {
  const l = headersOf(s); if (!l.length) return [];
  const put = (i, n) => save({ headers: { ...(pref('headers') || {}), [d.key]: { ...((pref('headers') || {})[d.key] || {}), [i]: n } } });
  return [h('h3', {}, 'RGB headers'), h('p', { class: 'hint', style: 'margin-bottom:10px' }, 'Fans and pumps get their light from these plugs on the motherboard. It cannot tell what is connected, so flash each one, look which part blinks, then name it.'),
    h('div', { class: 'card' }, l.map(x => { const n = named(d.key, x.i), who = n || x.port; return h('div', { class: 'plug' },
      h('div', { class: 'grow' }, h('b', {}, who), n && h('small', {}, x.port)), h('button', { class: 'btn', disabled: !x.leds, onclick: async e => { const b = e.currentTarget; b.disabled = true; b.textContent = 'Flashing'; await attempt(() => call('header_flash', { key: d.key, zone: +x.i })); b.disabled = false; b.textContent = 'Flash'; } }, 'Flash'),
      h('label', {}, 'Connected', h('select', { onchange: async e => { const v = e.target.value; await attempt(async () => { if (v === '-') await call('set', { key: d.key, id: 'size' + x.i, value: x.min }); else if (!x.leds) await call('set', { key: d.key, id: 'size' + x.i, value: Math.min(120, x.max) }); }); put(x.i, v === '-' ? '' : v); } }, h('option', { value: '' }, 'Not named'), PLUGGED.map(p => h('option', { selected: p === n }, p)), h('option', { value: '-', selected: !x.leds }, 'Nothing'))),
      h('label', {}, 'Lights', h('input', { type: 'number', min: x.min, max: x.max, value: x.leds, onchange: async e => { await attempt(() => call('set', { key: d.key, id: 'size' + x.i, value: Math.min(x.max, Math.max(x.min, Math.round(+e.target.value) || 0)) })); page(); } })),
      x.color && h('label', {}, 'Color', h('span', { class: 'ctl' }, CTL.color({ ...x.color, label: who }, v => attempt(() => call('set', { key: d.key, id: x.color.id, value: v })), ''))));
    })), h('p', { class: 'hint', style: 'margin-top:10px' }, 'Lower the number of lights only if an effect looks wrong. Parts on one splitter share a header and always look the same.')];
}
const admin = () => h('div', { class: 'note' }, h('p', {}, 'Fans and pumps have to be plugged into an RGB header of the motherboard. Fans on their own remote control box only work when that box is connected to the motherboard too.'), h('p', {}, 'Memory, motherboard and some graphics card lights are only visible when the lighting engine has administrator access. Memory also needs the PawnIO driver, which the OpenRGB website explains.'), h('div', { class: 'acts' }, h('button', { class: 'btn', onclick: e => start(e.currentTarget, true) }, 'Restart with administrator access'), h('button', { class: 'btn quiet', onclick: () => call('open', { what: 'openrgb' }) }, 'OpenRGB website')));
async function start(b, asAdmin) { b.disabled = true; b.textContent = 'Starting, this can take a minute'; await attempt(async () => { await call('lighting_start', { admin: asAdmin }); await call('prefs', { prefs: { lights: true } }); }); refresh(); }
function setup() {
  if (S.busy) return h('div', { class: 'note' }, h('p', { id: 'busy2' }, `${S.busy.what}${S.busy.at ? `, ${S.busy.at}%` : ''}`), h('progress', { max: 100, value: S.busy.at || null, 'aria-label': S.busy.what }));
  if (S.lighting.installed) return h('div', { class: 'note' }, h('p', {}, 'Lighting is not running.'), h('button', { class: 'btn go', onclick: e => start(e.currentTarget, false) }, 'Start lighting'));
  return h('div', { class: 'note' }, h('p', {}, 'Lighting is not set up yet. Koannecta downloads the free OpenRGB engine (about 22 MB), checks it and runs it in the background.'), h('div', { class: 'acts' }, h('button', { class: 'btn go', onclick: () => attempt(async () => { await call('prefs', { prefs: { lights: true } }); await call('engines'); }).then(refresh) }, 'Set up lighting'), h('button', { class: 'btn', onclick: () => attempt(() => call('lighting_connect')).then(refresh) }, 'Connect to running OpenRGB')));
}

// ---- Apps ----
const ASK = [['warn', 'Tell me'], ['pause', 'Leave their devices alone'], ['close', 'Close them']];
async function appsPage() {
  const soft = await call('software').catch(() => []);
  const brand = a => h('div', { class: 'line' }, h('div', {}, h('b', {}, a.name), h('small', { class: a.running ? 'bad' : '' }, a.running ? 'Running' : 'Not running')),
    h('label', {}, 'Start with Windows', h('input', { type: 'checkbox', class: 'switch', role: 'switch', checked: a.startup, disabled: !a.canStart, 'aria-label': `Start ${a.name} with Windows`, onchange: async e => { const on = e.target.checked; e.target.disabled = true; await attempt(() => call('software_startup', { id: a.id, on }), on ? `${a.name} starts with Windows again.` : `${a.name} no longer starts with Windows.`); page(); } })),
    a.running && h('button', { class: 'btn', onclick: e => closeApp(a, e.currentTarget) }, 'Close'));
  return [h('h1', {}, 'Apps'), h('p', { class: 'sub' }, 'The apps that came with your devices. Close them, or stop them from starting with Windows.'),
    soft.length ? h('div', { class: 'card' }, soft.map(brand)) : h('p', { class: 'hint' }, 'No apps from device brands were found.'),
    h('div', { class: 'card', style: 'margin-top:14px' }, h('div', { class: 'row wide' }, h('div', {}, h('div', { class: 'name', id: 'ask' }, 'When a device app is running'), h('p', { class: 'help' }, 'Two apps controlling one device undo each other\'s changes. When a device app closes, Koannecta applies your settings again.')), h('div', { class: 'ctl' }, h('div', { class: 'seg', role: 'group', 'aria-labelledby': 'ask' }, ASK.map(([v, n]) => h('button', { 'aria-pressed': String((pref('conflict') || 'warn') === v), onclick: () => save({ conflict: v }) }, n))))))];
}

// ---- Drivers ----
let drv = null, scanning = false, work = null, chosen = new Set();
const mb = n => n > 0 ? `${Math.max(1, Math.round(n / 1048576))} MB` : '';
async function scanDrivers() { scanning = true; page(); const r = await attempt(() => call('drivers')); scanning = false; if (r) { drv = r; chosen = new Set(r.updates.map(u => u.id)); } if (tab === 'drivers') page(); }
async function driversPage() {
  const head = [h('h1', {}, 'Drivers'), h('p', { class: 'sub' }, 'Checks every part of this computer. Drivers come from Windows Update and from the makers of your motherboard and graphics card.')];
  if (work) return [head, h('div', { class: 'note' }, h('p', { id: 'work', role: 'status' }, workText()), h('progress', { id: 'workbar', max: 100, 'aria-label': 'Progress' }), h('p', { class: 'hint' }, 'The screen can go black for a moment. Keep the computer on.'))];
  if (scanning) return [head, h('div', { class: 'note' }, h('p', { role: 'status' }, 'Looking for drivers. This can take a minute or two.'), h('progress', { 'aria-label': 'Looking for drivers' }))];
  if (!drv) return [head, h('button', { class: 'btn go', onclick: scanDrivers }, 'Scan this computer')];
  const d = drv, g = d.gpu, m = d.makers || {}, md = m.drivers || [], by = /asus/i.test(d.board?.maker) ? 'ASUS' : /micro-star|msi/i.test(d.board?.maker) ? 'MSI' : '', n = d.updates.length + (g?.newer ? 1 : 0) + md.filter(x => x.state === 'newer').length, link = l => h('div', { class: 'line' }, h('div', {}, h('b', {}, l.name), h('small', {}, l.what)), h('button', { class: 'btn', onclick: () => call('open', { what: l.id }) }, 'Open website'));
  const go = h('button', { class: 'btn go', disabled: !chosen.size, onclick: install }, '');
  const label = () => { go.textContent = chosen.size === d.updates.length ? 'Install all' : `Install ${chosen.size} selected`; go.disabled = !chosen.size; }; label();
  const own = x => h('div', { class: 'line' }, h('div', {}, h('b', {}, `${x.part}${x.chip ? `, ${x.chip}` : ''}`), h('small', {}, x.state === 'current' ? `Version ${x.have} is the newest.` : [x.have ? `Installed: ${x.have}. Newest: ${x.version}` : `Version ${x.version}`, x.date, x.size].filter(Boolean).join(', '))), x.state === 'current' ? h('span', { class: 'good' }, 'Up to date') : h('button', { class: 'btn' + (x.state === 'newer' ? ' go' : ''), onclick: () => fromMaker(x.id, x.part) }, 'Download and install'));
  const extra = md.filter(x => x.optional && x.state !== 'newer'), main = md.filter(x => !extra.includes(x)), bios = m.bios;
  return [head, h('div', { class: 'acts', style: 'margin-bottom:8px' }, h('b', { class: n || d.problems.length ? '' : 'good' }, n ? `${n} driver${n > 1 ? 's' : ''} available` : d.problems.length ? 'No updates found' : 'Everything is up to date'), h('button', { class: 'btn', onclick: scanDrivers }, 'Scan again')),
    d.error && h('p', { class: 'bad' }, d.error),
    d.problems.length > 0 && [h('h3', {}, 'Needs attention'), h('div', { class: 'card' }, d.problems.map(p => h('div', { class: 'line' }, h('div', {}, h('b', {}, p.name), h('small', { class: 'bad' }, p.text)))), h('div', { class: 'line' }, h('div', {}, h('small', {}, 'If no driver is offered below, look on the website of the motherboard or device maker.')), h('button', { class: 'btn', onclick: () => call('open', { what: 'device_manager' }) }, 'Open Device Manager')))],
    g && [h('h3', {}, 'Graphics card'), h('div', { class: 'card' }, h('div', { class: 'line' }, h('div', {}, h('b', {}, g.name), h('small', {}, g.newer ? `Installed: ${g.have}. Newest: ${g.latest}, ${g.size}` : `Version ${g.have} is the newest.`)), g.newer && h('button', { class: 'btn go', onclick: nvidia }, 'Download and install')))],
    d.updates.length > 0 && [h('h3', {}, 'From Windows Update'), h('div', { class: 'card' }, d.updates.map(u => h('label', { class: 'line', style: 'cursor:pointer' }, h('input', { type: 'checkbox', checked: chosen.has(u.id), 'aria-label': u.title, onchange: e => { e.target.checked ? chosen.add(u.id) : chosen.delete(u.id); label(); } }), h('div', {}, h('b', {}, u.model || u.title), h('small', {}, [u.maker, u.date, mb(u.size)].filter(Boolean).join(', '))))), h('div', { class: 'line' }, h('div', {}, h('small', {}, 'Windows asks for permission first. A restore point is made when System Protection is on.')), go))],
    by && !md.length && !bios && h('p', { class: 'hint', style: 'margin-top:20px' }, `${by} did not answer or does not list this motherboard. Scan again later, or use its website below.`),
    (main.length > 0 || bios) && [h('h3', {}, `From ${by || d.board.maker || 'the maker'} for this motherboard`), h('p', { class: 'hint', style: 'margin-bottom:10px' }, `${d.board.product}. Only drivers for parts found in this computer are listed.`), h('div', { class: 'card' }, main.map(own),
      bios && h('div', { class: 'line' }, h('div', {}, h('b', {}, 'BIOS'), h('small', {}, bios.newer ? `Installed: ${bios.have || 'unknown'}. Newest: ${bios.version}, ${bios.date}, ${bios.size}. Koannecta only downloads it. You install it from the BIOS menu.` : `Version ${bios.have} is the newest.`)), bios.newer ? h('button', { class: 'btn', onclick: () => fromMaker('bios', 'BIOS') }, 'Download') : h('span', { class: 'good' }, 'Up to date')))],
    extra.length > 0 && h('details', { style: 'margin-top:8px' }, h('summary', {}, `Only for some setups (${extra.length})`), h('p', { class: 'hint', style: 'margin-bottom:10px' }, 'Skip these unless you use RAID drives, Thunderbolt, or a display connected to the motherboard.'), h('div', { class: 'card' }, extra.map(own))),
    d.links.length > 0 && [h('h3', {}, 'Maker websites'), h('div', { class: 'card' }, d.links.map(link))],
    h('details', { style: 'margin-top:20px' }, h('summary', {}, `All installed drivers (${d.installed.length})`), h('div', { class: 'card' }, d.installed.map(i => h('div', { class: 'line' }, h('div', {}, h('b', {}, i.name), h('small', {}, [i.maker, i.version, i.date].filter(Boolean).join(', ')))))))];
}
const workText = () => work.state === 'maker' ? (work.at < 100 ? `Downloading ${work.title}, ${work.at || 0}%` : `Checking ${work.title}. If a setup window opens, follow it.`) : work.state === 'download' ? `Downloading the graphics driver, ${work.at}%` : work.state === 'install' ? `Installing ${work.title} (${work.at} of ${work.of})` : 'Getting ready';
async function install() {
  work = { state: 'prepare' }; page(); const r = await attempt(() => call('drivers_install', { ids: [...chosen] })); work = null;
  if (r) toast(r.failed.length ? `${r.ok} installed. Did not work: ${r.failed.join(', ')}` : `${r.ok} installed.${r.restart ? ' Restart the computer to finish.' : ''}`);
  if (r) scanDrivers(); else page();
}
async function fromMaker(id, title) {
  work = { state: 'maker', at: 0, title }; page(); const r = await attempt(async () => ({ file: await call('driver_maker', { id }) })); work = null;
  if (r && id === 'bios') toast(`${r.file} is in your Downloads folder.`); else if (r) toast('The setup has finished. A restart may be needed.');
  if (r && id !== 'bios') scanDrivers(); else page();
}
async function nvidia() { work = { state: 'download', at: 0 }; page(); const ok = await attempt(async () => { await call('driver_nvidia'); return true; }); work = null; if (ok) scanDrivers(); else page(); }

// ---- Profiles ----
async function profilesPage() {
  const open = await call('programs').catch(() => []);
  const name = h('input', { type: 'text', placeholder: 'Name, such as Shooters', maxLength: 60, 'aria-label': 'Name of the new profile', onkeydown: e => e.key === 'Enter' && add.click() });
  const add = h('button', { class: 'btn go', onclick: async () => { const id = await attempt(() => call('profile_add', { name: name.value })); if (id != null) refresh(); } }, 'Add profile');
  const act = (cmd, a) => attempt(() => call(cmd, a)).then(refresh);
  return [h('h1', {}, 'Profiles'), h('p', { class: 'sub' }, 'A profile remembers settings for every device. Select one, then change what should be different. The rest follows Default.'),
    h('div', { class: 'card' }, S.profiles.map(p => h('div', { class: 'prof' }, h('header', {}, h('b', {}, p.name), p.id === S.current && h('span', { class: 'tag' }, 'In use'), h('span', { class: 'hint' }, p.count === 1 ? '1 setting' : `${p.count} settings`), h('span', { class: 'sp' }), p.id !== S.current && h('button', { class: 'btn', onclick: () => act('profile_use', { id: p.id }) }, 'Use'), p.id !== 0 && h('button', { class: 'btn quiet', onclick: e => { const b = e.currentTarget; if (b.dataset.sure) act('profile_remove', { id: p.id }); else { b.dataset.sure = 1; b.textContent = 'Remove for good?'; setTimeout(() => { if (b.isConnected) { delete b.dataset.sure; b.textContent = 'Remove'; } }, 4000); } } }, 'Remove')),
      p.id !== 0 && h('label', {}, 'Switch automatically while these programs are in front', h('input', { type: 'text', value: p.apps.join(', '), placeholder: 'game.exe, launcher.exe', spellcheck: false, onchange: e => act('profile_edit', { id: p.id, apps: e.target.value.split(',') }) })), p.id !== 0 && open.length > 0 && h('select', { 'aria-label': `Add an open program to ${p.name}`, onchange: e => act('profile_edit', { id: p.id, apps: [...p.apps, e.target.value] }) }, h('option', { value: '' }, 'Add a program that is open now'), open.filter(o => !p.apps.includes(o)).map(o => h('option', { value: o }, o)))))),
    h('h3', {}, 'New profile'), h('div', { class: 'acts' }, name, add)];
}

// ---- Settings ----
async function settingsPage() {
  const auto = await call('autostart').catch(() => false), set = save;
  const r = (label, help, ctl) => h('div', { class: 'row' }, h('div', {}, h('div', { class: 'name' }, label), help && h('p', { class: 'help' }, help)), h('div', { class: 'ctl' }, ctl));
  const sw = (label, on, f) => h('input', { type: 'checkbox', class: 'switch', role: 'switch', checked: on, 'aria-label': label, onchange: e => f(e.target.checked) });
  const seg = (label, opts, now, f) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, opts.map(([v, n]) => h('button', { 'aria-pressed': String(v === now), onclick: () => f(v) }, n)));
  const file = cmd => T ? attempt(async () => { if (await T.core.invoke(cmd)) { toast(cmd[0] === 'e' ? 'Settings exported.' : 'Settings imported.'); refresh(); } }) : toast('Not available in the demo.');
  return [h('h1', {}, 'Settings'), h('p', { class: 'sub' }, `Koannecta ${S.version}`),
    h('h3', {}, 'Theme'), h('div', { class: 'themes', role: 'group', 'aria-label': 'Theme' }, THEMES.map(([v, n]) => h('button', { 'aria-pressed': String(v === document.documentElement.dataset.theme && (S.prefs.theme || 'auto') !== 'auto' || (v === 'auto' && (S.prefs.theme || 'auto') === 'auto')), onclick: () => set({ theme: v }) }, h('span', { class: 'swatch', 'data-theme': v === 'auto' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : v, 'aria-hidden': 'true' }, h('i'), h('i'), leaf('', true)), n))),
    h('h3', {}, 'General'), h('div', { class: 'card' },
    r('Size', '', seg('Size', [[.9, '90%'], [1, '100%'], [1.15, '115%'], [1.3, '130%']], S.prefs.zoom || 1, v => { T?.core.invoke('zoom', { scale: v }); set({ zoom: v }); })),
    r('Start with Windows', 'Restores settings that devices forget when they lose power.', sw('Start with Windows', auto, v => attempt(() => call('autostart', { on: v })))),
    r('Keep running when closed', 'Stays in the notification area so profiles can follow your programs.', sw('Keep running when closed', S.prefs.tray !== false, v => set({ tray: v }))),
    r('Start lighting automatically', '', sw('Start lighting automatically', S.prefs.lights !== false, v => set({ lights: v }))),
    r('Set up lighting and headsets for me', 'Downloads the free OpenRGB and HeadsetControl engines when they are missing.', sw('Set up lighting and headsets for me', S.prefs.engines !== false, v => set({ engines: v }).then(() => v && attempt(() => call('engines')))))),
    h('h3', {}, 'Backup'), h('div', { class: 'acts' }, h('button', { class: 'btn', onclick: () => file('export_settings') }, 'Export settings'), h('button', { class: 'btn', onclick: () => file('import_settings') }, 'Import settings')),
    h('h3', {}, 'About'), h('p', { class: 'hint' }, 'Made by M4TDOA. Not made or endorsed by the brands it supports. No account, no tracking.'), h('div', { class: 'acts', style: 'margin-top:12px' }, h('button', { class: 'btn', onclick: () => call('open', { what: 'repo' }) }, 'Source code'), h('button', { class: 'btn', onclick: () => report() }, 'Report a problem'))];
}

// ---- Window ----
for (const b of document.querySelectorAll('[data-win]')) b.addEventListener('click', () => T?.window.getCurrentWindow()[b.dataset.win]());
document.addEventListener('contextmenu', e => { if (T && !e.target.closest('input')) e.preventDefault(); });
let soon; const later = () => { clearTimeout(soon); soon = setTimeout(refresh, 150); };
if (T) { T.event.listen('changed', later); T.event.listen('busy', e => { S.busy = e.payload; chrome(); if (tab === 'lights') page(); }); T.event.listen('closed', e => toast(`${e.payload} was closed.`)); T.event.listen('driver', e => { if (!work || e.payload.state === 'done') return; work = e.payload; const t = $('#work'), b = $('#workbar'); if (t) t.textContent = workText(); if (b && work.at != null && work.state !== 'install') b.value = work.at; }); }
else { let n; setInterval(async () => { const t = await (await fetch('/tick')).text(); if (n !== undefined && n !== t) later(); n = t; }, 1000); }
refresh().then(() => { if (T && S.prefs.zoom) T.core.invoke('zoom', { scale: S.prefs.zoom }); }).catch(e => toast(String(e)));
