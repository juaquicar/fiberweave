// Screenshot a page once it reports ready: node shot.mjs URL out.png [--w 1600 --h 900] [--wait ms] [--eval "js"] [--after ms]
import puppeteer from 'puppeteer-core';
const args = process.argv.slice(2);
const opt = (k, d) => { const i = args.indexOf(k); return i >= 0 ? args[i + 1] : d; };
const [url, out] = args;
const W = +opt('--w', 1600), H = +opt('--h', 900);
const browser = await puppeteer.launch({
  executablePath: '/usr/bin/google-chrome', headless: 'new',
  args: ['--no-sandbox', '--use-gl=angle', '--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist', '--hide-scrollbars', `--window-size=${W},${H}`],
});
const page = await browser.newPage();
await page.setViewport({ width: W, height: H, deviceScaleFactor: +opt('--dpr', 1) });
page.on('pageerror', (e) => console.error('pageerror', e.message));
page.on('console', (m) => { if (m.type() === 'error' || m.type() === 'warning') console.error('console', m.text().slice(0, 300)); });
await page.goto(url, { waitUntil: 'networkidle2', timeout: 90000 });
if (opt('--ready', '1') === '1') await page.waitForFunction('window.__ready === true', { timeout: 90000 });
await new Promise((r) => setTimeout(r, +opt('--wait', 12000)));
if (opt('--eval', null)) { console.log(JSON.stringify(await page.evaluate(opt('--eval')))); await new Promise((r) => setTimeout(r, +opt('--after', 1500))); }
await page.screenshot({ path: out, type: out.endsWith('.jpg') ? 'jpeg' : 'png' });
await browser.close();
