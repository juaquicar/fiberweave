// node slide.mjs slides.html scene lang out.png
import puppeteer from 'puppeteer-core';
import path from 'node:path';
const [html, scene, lang, out] = process.argv.slice(2);
const browser = await puppeteer.launch({ executablePath: '/usr/bin/google-chrome', headless: 'new', args: ['--no-sandbox', '--hide-scrollbars'] });
const page = await browser.newPage();
await page.setViewport({ width: 1920, height: 1080, deviceScaleFactor: 2 });
await page.goto('file://' + path.resolve(html) + `?s=${scene}&lang=${lang}`, { waitUntil: 'networkidle0' });
await page.screenshot({ path: out });
await browser.close();
