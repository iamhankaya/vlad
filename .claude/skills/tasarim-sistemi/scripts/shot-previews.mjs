// Design System bileşen önizlemelerini (components/<Comp>/preview.html) PNG'ye çizer; taşma, font, konsol hatası bildirir.
// Kullanım: node shot-previews.mjs <ds-project-dir> <out-dir> [--theme=<palet-id>] [Comp ...]
// Çıkış 1 = en az bir uyarı. Satır başına: ad, içerik yüksekliği, @dsCard height, scrollWidth (>genişlik = yatay taşma), yüklenen font sayısı, hatalar.
import fs from 'node:fs';
import path from 'node:path';
import { launch, args } from './pw.mjs';

const { pos, opt } = args();
if (pos.length < 2) { console.error('kullanım: node shot-previews.mjs <ds-project-dir> <out-dir> [--theme=id] [Comp ...]'); process.exit(2); }
const P = path.resolve(pos[0]), OUT = path.resolve(pos[1]), only = pos.slice(2);
const T = JSON.parse(fs.readFileSync(path.join(P, 'tokens.json'), 'utf8'));
const theme = opt.theme || T.color.themes[0].id;
fs.mkdirSync(OUT, { recursive: true });
const css = fs.readFileSync(path.join(P, 'tokens.css'), 'utf8');
const b = await launch();
let bad = 0;
for (const n of fs.readdirSync(path.join(P, 'components'))) {
  if (only.length && !only.includes(n)) continue;
  const f = path.join(P, 'components', n, 'preview.html');
  if (!fs.existsSync(f)) continue;
  const first = fs.readFileSync(f, 'utf8').split('\n')[0];
  const w = Number(/width=(\d+)/.exec(first)?.[1] ?? (n === 'Cover' ? 960 : 390));
  const pg = await b.newPage({ viewport: { width: w, height: 100 }, deviceScaleFactor: 2 });
  const errs = []; pg.on('pageerror', e => errs.push(String(e))); pg.on('console', m => m.type() === 'error' && errs.push(m.text()));
  await pg.goto('file://' + f);
  await pg.addStyleTag({ content: css });
  await pg.evaluate(t => document.documentElement.setAttribute('data-theme', t), theme);
  await pg.evaluate(() => document.fonts.ready);
  await pg.waitForTimeout(400);
  const info = await pg.evaluate(() => ({ h: document.documentElement.scrollHeight, sw: document.documentElement.scrollWidth, fonts: [...document.fonts].filter(f => f.status === 'loaded').length }));
  const markerH = /height=(\d+)/.exec(first)?.[1];
  await pg.screenshot({ path: path.join(OUT, n + (theme === T.color.themes[0].id ? '' : '.' + theme) + '.png'), fullPage: true });
  const warn = [];
  if (info.sw > w) warn.push('YATAY TAŞMA');
  if (markerH && info.h > Number(markerH)) warn.push('İÇERİK @dsCard height DEĞERİNDEN UZUN (kartta kesilir)');
  if (!/@dsCard/.test(first)) warn.push('@dsCard işareti yok');
  if (info.fonts === 0) warn.push('FONT YÜKLENMEDİ');
  if (errs.length) warn.push('ERR ' + errs.join(';'));
  if (warn.length) bad++;
  console.log(n, 'contentH', info.h, 'markerH', markerH, 'scrollW', info.sw, 'fonts', info.fonts, warn.join(' '));
  await pg.close();
}
await b.close();
process.exit(bad ? 1 : 0);
