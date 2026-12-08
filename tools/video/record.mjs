// Record the demo as numbered frames, one folder per scene, driving the page
// with a virtual clock so every frame is exactly 1/FPS apart.
// usage: node record.mjs http://127.0.0.1:8911/demo/ frames_en en timings_en.json [scene ...]
import puppeteer from 'puppeteer-core';
import fs from 'node:fs';
import path from 'node:path';
const [base, outDir, lang = 'en', timingsFile, ...only] = process.argv.slice(2);
// scene lengths and the moment each narration line starts, from `make.py LANG timings`
const TM = JSON.parse(fs.readFileSync(timingsFile, 'utf8'));
const W = 1920, H = 1080, FPS = 25;
const browser = await puppeteer.launch({
  executablePath: '/usr/bin/google-chrome', headless: 'new',
  args: ['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--hide-scrollbars', `--window-size=${W},${H}`],
});
const page = await browser.newPage();
await page.evaluateOnNewDocument(() => {
  let on = false, now = 0, base = 0, dbase = 0, seq = 1e9, timers = [], rafs = [];
  const rp = performance.now.bind(performance), rd = Date.now.bind(Date);
  const st = window.setTimeout.bind(window), ct = window.clearTimeout.bind(window);
  const raf = window.requestAnimationFrame.bind(window), caf = window.cancelAnimationFrame.bind(window);
  performance.now = () => (on ? base + now : rp());
  Date.now = () => (on ? dbase + now : rd());
  window.setTimeout = (fn, ms = 0, ...a) => { if (!on) return st(fn, ms, ...a); timers.push({ id: seq, t: now + ms, fn: () => fn(...a) }); return seq++; };
  window.clearTimeout = (id) => { if (id >= 1e9) timers = timers.filter((t) => t.id !== id); else ct(id); };
  window.requestAnimationFrame = (fn) => { if (!on) return raf(fn); rafs.push({ id: seq, fn }); return seq++; };
  window.cancelAnimationFrame = (id) => { if (id >= 1e9) rafs = rafs.filter((t) => t.id !== id); else caf(id); };
  window.__vtOn = () => { base = rp(); dbase = rd(); on = true; };
  window.__vtStep = (dt) => {
    const end = now + dt;
    for (;;) {
      timers.sort((a, b) => a.t - b.t);
      if (!timers.length || timers[0].t > end) break;
      const t = timers.shift(); now = Math.max(now, t.t); try { t.fn(); } catch (e) { console.error(e); }
    }
    now = end;
    const r = rafs; rafs = [];
    for (const f of r) { try { f.fn(base + now); } catch (e) { console.error(e); } }
  };
});
await page.setViewport({ width: W, height: H, deviceScaleFactor: 1 });
page.on('pageerror', (e) => console.error('pageerror', e.message));
await page.goto(`${base}?lang=${lang}&town=santa-fe`, { waitUntil: 'networkidle2', timeout: 90000 });
await page.waitForFunction('window.__ready === true', { timeout: 90000 });
await new Promise((r) => setTimeout(r, 9000));   // let the basemap tiles arrive
// software compositing makes the frosted-glass blur very slow; an opaque panel looks the same on video
await page.addStyleTag({ content: '.panel{backdrop-filter:none!important;-webkit-backdrop-filter:none!important;background:rgba(9,14,26,.93)!important}' });
await page.evaluate(() => window.__vtOn());

const ev = (fn, ...a) => page.evaluate(fn, ...a);
let dir = null, n = 0;
async function frames(seconds, each) {
  const total = Math.round(seconds * FPS);
  for (let i = 0; i < total; i++) {
    if (each) await each(i / FPS, i);
    await ev((dt) => window.__vtStep(dt), 1000 / FPS);
    await new Promise((r) => setTimeout(r, 30));
    await page.screenshot({ path: path.join(dir, `f${String(n++).padStart(5, '0')}.jpg`), type: 'jpeg', quality: 93, optimizeForSpeed: true });
  }
}
const at = (marks) => { const done = new Set(); return async (t) => { for (const [when, fn] of marks) if (t >= when && !done.has(when)) { done.add(when); await fn(); } }; };
const setSel = (id, v) => ev((id, v) => { const s = document.getElementById(id); s.value = v; s.dispatchEvent(new Event('change')); }, id, v);
const fit = (ms = 0) => ev((ms) => { const p = window.__fw.plan(), h = p.homes; const q = (a) => { const s = Float64Array.from(a).sort(); return [s[Math.round(s.length * 0.03)], s[Math.round((s.length - 1) * 0.97)]]; }; const [w, e] = q(h.lon), [s, n] = q(h.lat); window.__map.fitBounds([[w, s], [e, n]], { padding: { top: 70, bottom: 70, left: 390, right: 400 }, duration: ms }); }, ms);

const scenes = {
  // the network grows out of the central office
  async build({ dur, lines }) {
    // only the central office while the narrator explains where the data comes from
    await ev(() => { window.__fw.play(1e9); });
    const start = lines[1] - 2.2;
    await frames(dur, at([[start, () => ev((ms) => window.__fw.play(ms), (dur - start - 3.2) * 1000)]]));
  },
  // one home, and every decibel between it and the central office
  async light({ dur, lines }) {
    const far = await ev(() => window.__fw.home((h, i) => h.len_m[i]));
    const mid = await ev(() => window.__fw.home((h, i) => (h.units[i] >= 6 && h.len_m[i] > 900 ? -Math.abs(h.len_m[i] - 1400) : -1e9)));
    await frames(dur, at([
      [lines[1] - 0.5, () => ev((i) => window.__fw.select(i), far)],
      [lines[2] - 0.3, () => ev((i) => window.__fw.select(i), mid)],
    ]));
    await ev(() => window.__fw.select(-1));
  },
  // drag the central office across town; the design follows
  async drag({ dur, lines }) {
    const { a, b, c } = await ev(() => { const p = window.__fw.plan(), h = p.homes; const q = (arr, f) => { const s = Float64Array.from(arr).sort(); return s[Math.round((s.length - 1) * f)]; };
      return { a: [p.co.lon, p.co.lat], b: [q(h.lon, 0.08), q(h.lat, 0.25)], c: [q(h.lon, 0.9), q(h.lat, 0.7)] }; });
    const lerp = (p, q, f) => [p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f];
    const ease = (f) => f * f * (3 - 2 * f);
    const t0 = lines[1] - 0.6, t3 = dur - 2.8, t1 = t0 + (t3 - t0) * 0.46, t2 = t1 + 0.3;
    let auto = false;
    await frames(dur, async (t) => {
      let pos = null;
      if (t > t0 && t <= t1) pos = lerp(a, b, ease((t - t0) / (t1 - t0)));
      else if (t > t2 && t <= t3) pos = lerp(b, c, ease((t - t2) / (t3 - t2)));
      if (pos) await ev((lon, lat) => window.__fw.co(lon, lat), pos[0], pos[1]);
      if (!auto && t >= dur - 2.2) { auto = true; await ev(() => document.getElementById('b-auto').click()); }
    });
  },
  // split the light too many ways and the town goes dark
  async split({ dur, lines }) {
    await frames(dur, at([
      [lines[0] + 3.3, () => setSel('c-l1', '16')],
      [lines[0] + 6.2, () => setSel('c-l2', '16')],
      [lines[1] + 1.0, () => setSel('c-pon', 'gpon-c+')],
    ]));
    await setSel('c-l1', '8'); await setSel('c-l2', '8'); await setSel('c-pon', 'gpon-b+');
  },
  // one cut, and who loses service
  async cut({ dur, lines }) {
    const { small, big } = await ev(() => { const p = window.__fw.plan(), t = p.tree; let small = -1, big = -1, bv = 0;
      for (let v = 1; v < t.parent.length; v++) {
        if (small < 0 && t.feeder[v] === 0 && t.distribution[v] >= 6 && t.distribution[v] <= 9) small = v;
        if (t.feeder[v] > bv && t.depth[v] > 250) { bv = t.feeder[v]; big = v; }
      }
      return { small, big }; });
    await frames(dur, at([
      [0.4, () => ev(() => window.__fw.cutMode(true))],
      [2.0, () => ev((v) => window.__fw.cutAt(v), small)],
      [lines[1] - 0.7, () => ev((v) => window.__fw.cutAt(v), big)],
    ]));
    await ev(() => window.__fw.cutMode(false));
  },
  // any town: type it and watch
  async search({ dur }) {
    const text = 'Palmanova, Italy';
    let typed = 0;
    await frames(2.8, async (t, i) => {
      if (t > 0.3 && i % 3 === 0 && typed < text.length) { typed++; await ev((s) => { const q = document.getElementById('q'); q.focus(); q.value = s; }, text.slice(0, typed)); }
    });
    await ev(() => { window.__fw.example('palmanova'); });
    // waitForFunction polls on requestAnimationFrame, which the virtual clock owns: poll by hand
    for (let i = 0; i < 300; i++) {
      if (await ev(() => !!window.__fw.plan() && window.__fw.plan().name.includes('Palmanova'))) break;
      await ev(() => window.__vtStep(1));
      await new Promise((r) => setTimeout(r, 100));
    }
    for (let i = 0; i < 70; i++) { await ev(() => window.__vtStep(1)); await new Promise((r) => setTimeout(r, 100)); }   // tiles for the new town
    await ev(() => { window.__map.triggerRepaint(); window.__fw.play(); });
    await frames(dur - 2.8);
  },
};
for (const name of Object.keys(scenes)) {
  if (only.length && !only.includes(name)) continue;
  dir = path.join(outDir, name); fs.rmSync(dir, { recursive: true, force: true }); fs.mkdirSync(dir, { recursive: true }); n = 0;
  const t0 = Date.now();
  if (name !== 'search') await fit(0);
  await scenes[name](TM[name]);
  console.log(`${name}: ${n} frames (${(n / FPS).toFixed(1)} s) in ${((Date.now() - t0) / 1000).toFixed(0)} s`);
}
await browser.close();
