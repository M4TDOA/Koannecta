// Takes the screenshots for the README and website from the demo: node tools/shots.mjs (needs playwright and `cargo run --bin demo`)
import { createRequire } from 'module';
import { execSync } from 'child_process';
const { chromium } = createRequire(execSync('npm root -g').toString().trim() + '/')('playwright');
const out = process.argv[2] || 'docs/img', b = await chromium.launch(), errors = [];
const p = await b.newPage({ viewport: { width: 1180, height: 780 }, deviceScaleFactor: 1.5, colorScheme: 'dark' });
p.on('pageerror', e => errors.push(e.message)); p.on('console', m => m.type() === 'error' && errors.push(m.text()));
await p.goto('http://127.0.0.1:8099/'); await p.waitForSelector('.twig'); await p.waitForTimeout(400);
const shot = async n => { await p.mouse.move(1, 300); await p.waitForTimeout(350); await p.screenshot({ path: `${out}/${n}.png` }); };
const device = async t => { await p.click(`.twig:has-text("${t}")`); await p.waitForTimeout(400); };
const tab = async t => { await p.click(`#tabs button:has-text("${t}")`); await p.waitForTimeout(400); };
await device('Basilisk'); await shot('mouse');
await device('SUPERSTRIKE'); await shot('logitech');
await device('Q6 Max'); await shot('keyboard');
await device('Rival 3'); await shot('buttons');
await device('K70'); await shot('recognized');
await device('Zenless'); await p.waitForTimeout(1500); await p.evaluate(() => [...document.querySelectorAll('h3')].find(x => x.textContent === 'Sticks').scrollIntoView()); await shot('controller');
await device('Example 27'); await shot('display');
await device('Pointer'); await shot('windows');
await p.setViewportSize({ width: 900, height: 595 }); await tab('Lighting'); await p.click('.lamp >> nth=0'); await p.waitForSelector('.plug'); await p.selectOption('.plug >> nth=0 >> select', 'Fans'); await p.waitForTimeout(500); await p.selectOption('.plug >> nth=1 >> select', 'AIO pump'); await p.waitForTimeout(500); await shot('headers'); await p.click('text=All lights'); await p.waitForTimeout(400); await shot('lighting'); await p.click('.lamp >> nth=1'); await p.waitForTimeout(300); await shot('light');
await tab('Profiles'); await p.fill('.acts input', 'Shooters'); await p.click('text=Add profile'); await p.waitForTimeout(600); await p.fill('.prof input', 'cs2.exe, valorant.exe'); await p.press('.prof input', 'Tab'); await p.waitForTimeout(400); await p.click('.prof >> nth=1 >> text=Use'); await p.waitForTimeout(600); await shot('profiles');
await tab('Apps'); await p.waitForTimeout(300); await shot('apps'); await tab('Drivers'); await p.click('text=Scan this computer'); await p.waitForTimeout(700); await shot('drivers'); await p.evaluate(() => [...document.querySelectorAll('h3')].find(x => /motherboard/.test(x.textContent)).scrollIntoView()); await shot('maker'); await p.setViewportSize({ width: 1180, height: 780 }); await tab('Devices'); await device('Basilisk'); await p.click('.title .star'); await p.waitForTimeout(300); await device('Xbox'); await p.click('text=Remove from list'); await p.waitForTimeout(500); await p.click('.foot .btn'); await p.waitForTimeout(400); await shot('add'); await p.fill('.find', 'superlight'); await p.waitForTimeout(200); await p.waitForTimeout(3600); await p.click('.dev >> nth=1 >> summary'); await shot('known'); await p.setViewportSize({ width: 900, height: 595 }); await tab('Settings'); await shot('settings'); await p.setViewportSize({ width: 1180, height: 780 });
await p.click('.themes button:has-text("Daylight")'); await p.waitForTimeout(400); await tab('Devices'); await device('Basilisk'); await shot('mouse-light');
for (const [t, n] of [['Ocean', 'ocean'], ['Sakura', 'sakura'], ['Arcade', 'arcade'], ['Ember', 'ember']]) { await tab('Settings'); await p.click(`.themes button:has-text("${t}")`); await p.waitForTimeout(400); await tab('Devices'); await device('Basilisk'); await shot('theme-' + n); }
await b.close(); if (errors.length) { console.error(errors); process.exit(1); }
