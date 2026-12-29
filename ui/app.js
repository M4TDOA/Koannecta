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
const TABS = [['devices', 'Devices'], ['lights', 'Lighting'], ['profiles', 'Profiles'], ['settings', 'Settings']];
const KIND = { mouse: 'Mouse', keyboard: 'Keyboard', headset: 'Headset', controller: 'Controller', display: 'Display', lighting: 'Light', receiver: 'Receiver', pointer: 'Every mouse', typing: 'Every keyboard', other: 'Device' };
const dev = k => S.devices.find(d => d.key === k);
let toastOff; const toast = m => { const t = $('#toast'); t.textContent = m; t.classList.add('on'); clearTimeout(toastOff); toastOff = setTimeout(() => t.classList.remove('on'), 3500); };
const attempt = async (f, ok) => { try { const r = await f(); if (ok) toast(ok); return r; } catch (e) { toast(String(e)); } };

async function refresh() {
  S = await call('state'); ready = true;
  if (!dev(key) || dev(key).kind === 'lighting') key = (list()[0] || {}).key || null;
  applyPrefs(); chrome(); if (!holding && !document.activeElement?.closest?.('#page input:not([type=checkbox]), #page select')) await page();
}
/** Devices in the order of the sidebar: things that can be changed come first. */
function list() {
  const rank = d => (d.via || d.lights?.length ? 0 : 10) + ['mouse', 'keyboard', 'headset', 'controller', 'receiver', 'other'].indexOf(d.kind);
  return S.devices.filter(d => d.kind !== 'lighting' && !isWindows(d)).sort((a, b) => rank(a) - rank(b)).concat(S.devices.filter(isWindows));
}
const isWindows = d => ['display', 'pointer', 'typing'].includes(d.kind);

function applyPrefs() {
  const t = S.prefs.theme || 'auto';
  document.documentElement.dataset.theme = t === 'auto' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : t;
}
matchMedia('(prefers-color-scheme: light)').addEventListener('change', applyPrefs);

function chrome() {
  $('#tabs').replaceChildren(...TABS.map(([id, n]) => h('button', { 'aria-current': tab === id ? 'page' : null, onclick: () => go(id) }, n)));
  const p = $('#profile select');
  p.replaceChildren(...S.profiles.map(x => h('option', { value: String(x.id) }, x.name))); p.value = String(S.current);
  $('#profile').hidden = S.profiles.length < 2;
  const item = d => h('li', {}, h('button', { class: 'twig' + (d.via || d.lights?.length ? '' : ' bare'), 'aria-current': tab === 'devices' && key === d.key ? 'true' : null, onclick: () => { key = d.key; go('devices'); } },
    h('b', {}, d.name), h('small', {}, [d.brand !== 'Windows' && d.brand, KIND[d.kind], d.battery && d.battery.level + '%'].filter(Boolean).join(', '))));
  const mine = list().filter(d => !isWindows(d)), win = list().filter(isWindows);
  $('#side').replaceChildren(h('ul', { class: 'trunk' }, mine.length ? [h('h2', {}, 'Connected'), mine.map(item)] : null, win.length ? [h('h2', {}, 'Displays and Windows'), win.map(item)] : null));
  $('#side').hidden = tab !== 'devices';
}
$('#profile select').addEventListener('change', e => attempt(() => call('profile_use', { id: +e.target.value })).then(refresh));
const go = id => { tab = id; chrome(); page().then(() => { $('#page').scrollTop = 0; $('#page').focus({ preventScroll: true }); }); };

async function page() {
  const mine = ++busy; cancelAnimationFrame(padLoop);
  const out = await ({ devices: devicePage, lights: lightsPage, profiles: profilesPage, settings: settingsPage })[tab]();
  if (mine !== busy) return;
  const top = $('#page').scrollTop; $('#page').replaceChildren(...[out].flat(9).filter(Boolean)); $('#page').scrollTop = top;
}

// ---- Devices ----
/** What each device last reported. */
const shown = {}, read = async k => shown[k] = await call('read', { key: k }).catch(() => []);
async function devicePage() {
  const d = dev(key);
  if (!d) return h('div', { class: 'empty' }, icon(), h('h1', {}, ready ? 'No devices found' : 'Looking for devices'), ready && h('p', { class: 'hint' }, 'Connect a device by USB or turn on a wireless one.'), ready && h('button', { class: 'btn', onclick: () => call('scan').then(refresh) }, 'Search again'));
  const own = await read(d.key), lights = await Promise.all((d.lights || []).map(async k => [k, await read(k)]));
  const b = d.battery, head = [h('h1', {}, d.name), h('p', { class: 'sub' }, d.brand && h('span', {}, d.brand), h('span', {}, KIND[d.kind]), b && h('span', { class: b.level <= 15 && !b.charging ? 'low' : '' }, `Battery ${b.level}%${b.charging ? ', charging' : ''}`), d.firmware && h('span', {}, 'Firmware ' + d.firmware), d.kind !== 'display' && d.note && d.via && h('span', {}, d.note))];
  const body = [groups(d.key, own), lights.map(([k, s]) => groups(k, s))].flat();
  if (own.some(s => !s.readable)) body.unshift(h('p', { class: 'hint' }, d.kind === 'headset' ? 'This headset cannot report its settings. The values shown are the last ones set here.' : 'This device cannot report its settings. The values shown are the last ones set here, or the factory settings.'));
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
async function report(d) {
  const r = await attempt(() => call('report', { key: d.key })); if (!r) return;
  await attempt(() => navigator.clipboard.writeText(r), 'Device details copied. Paste them into the report.'); call('open', { what: 'issue' });
}
const ORDER = ['Sensor', 'Pointer', 'Picture', 'Buttons', 'Wheel', 'Keys', 'Repeat', 'Shortcuts', 'Microphone', 'Sound', 'Color balance', 'Lighting', 'Zones', 'Power'];
function groups(k, settings) {
  return ORDER.filter(g => settings.some(s => s.group === g)).map(g => h('section', {}, h('h3', {}, g), h('div', { class: 'card' }, settings.filter(s => s.group === g).map(s => row(k, s)))));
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
    return h('div', { class: 'keys' }, s.buttons.map(b => { const now = v[b.value] ?? ''; return h('label', {}, b.label, h('select', { onchange: e => { if (e.target.value) v[b.value] = e.target.value; else delete v[b.value]; send(v); } }, h('option', { value: '' }, 'Default'), s.actions.map(([g, a]) => h('optgroup', { label: g }, a.map(o => h('option', { value: o.value, selected: o.value === now }, o.label)))))); }));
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
let installing = null, opened = null;
async function lightsPage() {
  const all = S.devices.filter(d => d.kind === 'lighting');
  const head = [h('h1', {}, 'Lighting'), h('p', { class: 'sub' }, all.length ? 'Set every light at once, or select one to change its effect.' : 'Lights on motherboards, memory, graphics cards, fans, keyboards and more.')];
  if (!S.lighting.running) return [head, setup()];
  if (!all.length) return [head, h('div', { class: 'note' }, h('p', {}, 'The lighting engine is running but found no lights it supports.'), admin())];
  if (opened && !dev(opened)) opened = null;
  const one = opened && dev(opened);
  if (one) return [h('button', { class: 'btn quiet', style: 'padding-left:0', onclick: () => { opened = null; page(); } }, '← All lights'), h('h1', {}, one.name), h('p', { class: 'sub' }, one.brand, h('span', {}, one.note[0].toUpperCase() + one.note.slice(1))), groups(one.key, await read(one.key))];
  const state = await Promise.all(all.map(d => read(d.key)));
  const pick = h('input', { type: 'color', value: state.map(s => s.find(x => x.id === 'color')?.value).find(Boolean) || '#7fcb9b', 'aria-label': 'Color for all lights' });
  const every = c => attempt(async () => { const n = await call('light_all', { color: c }); toast(c === '#000000' ? `${n} lights turned off.` : `Color set on ${n} lights.`); page(); });
  return [head, h('div', { class: 'card all' }, h('span', { class: 'name' }, 'All lights'), pick, h('button', { class: 'btn go', onclick: () => every(pick.value) }, 'Apply to all'), h('button', { class: 'btn', onclick: () => every('#000000') }, 'Turn all off')),
    h('div', { class: 'card' }, all.map((d, i) => { const g = id => state[i].find(x => x.id === id)?.value; return h('button', { class: 'lamp', onclick: () => { opened = d.key; page(); } }, h('i', { style: g('color') ? `--c:${g('color')}` : '' }), h('span', {}, h('b', {}, d.name), h('small', {}, d.note[0].toUpperCase() + d.note.slice(1))), h('span', { class: 'hint' }, g('mode') || '')); })), h('h3', {}, 'Missing a light?'), admin()];
}
const admin = () => h('div', { class: 'note' }, h('p', {}, 'Memory, motherboard and some graphics card lights are only visible when the lighting engine has administrator access. Memory also needs the PawnIO driver, which the OpenRGB website explains.'), h('div', { class: 'acts' }, h('button', { class: 'btn', onclick: e => start(e.currentTarget, true) }, 'Restart with administrator access'), h('button', { class: 'btn quiet', onclick: () => call('open', { what: 'openrgb' }) }, 'OpenRGB website')));
async function start(b, asAdmin) { b.disabled = true; b.textContent = 'Starting, this can take a minute'; await attempt(async () => { await call('lighting_start', { admin: asAdmin }); await call('prefs', { prefs: { lights: true } }); }); refresh(); }
function setup() {
  if (S.lighting.installed) return h('div', { class: 'note' }, h('p', {}, 'The lighting engine is installed but not running.'), h('button', { class: 'btn go', onclick: e => start(e.currentTarget, false) }, 'Start lighting'));
  const go = h('button', { class: 'btn go', disabled: installing !== null, onclick: async () => { installing = 0; page(); const ok = await attempt(async () => { await call('lighting_install'); return true; }); installing = null; await refresh(); if (ok) $('.note .go')?.click(); } }, installing === null ? 'Install lighting engine' : 'Installing');
  return h('div', { class: 'note' }, h('p', {}, 'Lighting uses OpenRGB, a free program that supports lights from most brands. Koannecta downloads the official version (about 22 MB), checks it, and runs it in the background.'), h('div', { class: 'acts' }, go, installing !== null && h('progress', { id: 'inst', max: 100, value: installing, 'aria-label': 'Download' })), h('p', { class: 'hint' }, 'Already use OpenRGB? Start its SDK server and Koannecta connects to it.'), h('button', { class: 'btn', onclick: () => attempt(() => call('lighting_connect')).then(refresh) }, 'Connect to running OpenRGB'));
}

// ---- Profiles ----
async function profilesPage() {
  const name = h('input', { type: 'text', placeholder: 'Name, such as Shooters', maxLength: 60, 'aria-label': 'Name of the new profile', onkeydown: e => e.key === 'Enter' && add.click() });
  const add = h('button', { class: 'btn go', onclick: async () => { const id = await attempt(() => call('profile_add', { name: name.value })); if (id != null) refresh(); } }, 'Add profile');
  const act = (cmd, a) => attempt(() => call(cmd, a)).then(refresh);
  return [h('h1', {}, 'Profiles'), h('p', { class: 'sub' }, 'A profile remembers settings for every device. Select one, then change what should be different. The rest follows Default.'),
    h('div', { class: 'card' }, S.profiles.map(p => h('div', { class: 'prof' }, h('header', {}, h('b', {}, p.name), p.id === S.current && h('span', { class: 'tag' }, 'In use'), h('span', { class: 'hint' }, p.count === 1 ? '1 setting' : `${p.count} settings`), h('span', { class: 'sp' }), p.id !== S.current && h('button', { class: 'btn', onclick: () => act('profile_use', { id: p.id }) }, 'Use'), p.id !== 0 && h('button', { class: 'btn quiet', onclick: e => { const b = e.currentTarget; if (b.dataset.sure) act('profile_remove', { id: p.id }); else { b.dataset.sure = 1; b.textContent = 'Remove for good?'; setTimeout(() => { if (b.isConnected) { delete b.dataset.sure; b.textContent = 'Remove'; } }, 4000); } } }, 'Remove')),
      p.id !== 0 && h('label', {}, 'Switch automatically while these programs are in front', h('input', { type: 'text', value: p.apps.join(', '), placeholder: 'game.exe, launcher.exe', spellcheck: false, onchange: e => act('profile_edit', { id: p.id, apps: e.target.value.split(',') }) }))))),
    h('h3', {}, 'New profile'), h('div', { class: 'acts' }, name, add)];
}

// ---- Settings ----
async function settingsPage() {
  const auto = await call('autostart').catch(() => false), pref = p => attempt(() => call('prefs', { prefs: p })).then(refresh);
  const r = (label, help, ctl) => h('div', { class: 'row' }, h('div', {}, h('div', { class: 'name' }, label), help && h('p', { class: 'help' }, help)), h('div', { class: 'ctl' }, ctl));
  const sw = (label, on, f) => h('input', { type: 'checkbox', class: 'switch', role: 'switch', checked: on, 'aria-label': label, onchange: e => f(e.target.checked) });
  const seg = (label, opts, now, f) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, opts.map(([v, n]) => h('button', { 'aria-pressed': String(v === now), onclick: () => f(v) }, n)));
  const file = cmd => T ? attempt(async () => { if (await T.core.invoke(cmd)) { toast(cmd[0] === 'e' ? 'Settings exported.' : 'Settings imported.'); refresh(); } }) : toast('Not available in the demo.');
  return [h('h1', {}, 'Settings'), h('p', { class: 'sub' }, `Koannecta ${S.version}`), h('div', { class: 'card' },
    r('Appearance', '', seg('Appearance', [['auto', 'Windows'], ['dark', 'Dark'], ['light', 'Light']], S.prefs.theme || 'auto', v => pref({ theme: v }))),
    r('Size', '', seg('Size', [[.9, '90%'], [1, '100%'], [1.15, '115%'], [1.3, '130%']], S.prefs.zoom || 1, v => { T?.core.invoke('zoom', { scale: v }); pref({ zoom: v }); })),
    r('Start with Windows', 'Restores settings that devices forget when they lose power.', sw('Start with Windows', auto, v => attempt(() => call('autostart', { on: v })))),
    r('Keep running when closed', 'Stays in the notification area so profiles can follow your programs.', sw('Keep running when closed', S.prefs.tray !== false, v => pref({ tray: v }))),
    r('Start lighting automatically', '', sw('Start lighting automatically', !!S.prefs.lights, v => pref({ lights: v })))),
    h('h3', {}, 'Headsets'), h('div', { class: 'note' }, h('p', {}, S.headsets ? 'HeadsetControl is in place. Supported headsets appear in Devices.' : 'Sidetone, battery and equalizer settings use HeadsetControl, a free program. Download headsetcontrol-windows-x86_64.exe, move it to the Koannecta data folder, then search for devices again.'), !S.headsets && h('div', { class: 'acts' }, h('button', { class: 'btn', onclick: () => call('open', { what: 'headsets' }) }, 'Get HeadsetControl'), h('button', { class: 'btn', onclick: () => call('open', { what: 'folder' }) }, 'Open data folder'), h('button', { class: 'btn', onclick: () => attempt(() => call('scan')).then(refresh) }, 'Search again'))),
    h('h3', {}, 'Backup'), h('div', { class: 'acts' }, h('button', { class: 'btn', onclick: () => file('export_settings') }, 'Export settings'), h('button', { class: 'btn', onclick: () => file('import_settings') }, 'Import settings')),
    h('h3', {}, 'About'), h('p', { class: 'hint' }, 'Made by M4TDOA. Not made or endorsed by the brands it supports. No account, no tracking.'), h('div', { class: 'acts', style: 'margin-top:12px' }, h('button', { class: 'btn', onclick: () => call('open', { what: 'repo' }) }, 'Source code'), h('button', { class: 'btn', onclick: () => call('open', { what: 'issue' }) }, 'Report a problem'))];
}

// ---- Window ----
for (const b of document.querySelectorAll('[data-win]')) b.addEventListener('click', () => T?.window.getCurrentWindow()[b.dataset.win]());
document.addEventListener('contextmenu', e => { if (T && !e.target.closest('input')) e.preventDefault(); });
let soon; const later = () => { clearTimeout(soon); soon = setTimeout(refresh, 150); };
if (T) { T.event.listen('changed', later); T.event.listen('install', e => { installing = e.payload; const p = $('#inst'); if (p) p.value = installing; }); }
else { let n; setInterval(async () => { const t = await (await fetch('/tick')).text(); if (n !== undefined && n !== t) later(); n = t; }, 1000); }
refresh().then(() => { if (T && S.prefs.zoom) T.core.invoke('zoom', { scale: S.prefs.zoom }); }).catch(e => toast(String(e)));
