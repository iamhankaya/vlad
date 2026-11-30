// Görsellerden numaralı JPG pafta (telefonda okunur) üretir: referans seçimi, varyant karşılaştırma.
// Kullanım:
//   node contact-sheet.mjs <out-prefix> <görsel ...> [--cols=4] [--per=12] [--prefix=] [--start=1] [--title="..."] [--labels="A · Afiş,B · Pano"] [--dark] [--ratio=4/3]
//   node contact-sheet.mjs <out-prefix> --list=items.json [...]   items.json: [{"f":"yol.jpg","name":"başlık"}, ...]
// Çıktı: <out-prefix>-1.jpg, -2.jpg ... (her biri en çok --per görsel). Numaralar paftalar boyunca sürer (D1..Dn gibi --prefix=D).
// --labels verilirse numara yerine etiket basılır (varyant karşılaştırma: --cols=3 --labels="A · Afiş,B · Pano,C · Işık" --dark).
import fs from 'node:fs';
import path from 'node:path';
import { launch, args } from './pw.mjs';

const { pos, opt } = args();
if (!pos[0] || (pos.length < 2 && !opt.list)) { console.error('kullanım: node contact-sheet.mjs <out-prefix> <görsel ...> | --list=items.json [--cols --per --prefix --start --title --labels --dark --ratio]'); process.exit(2); }
const outPrefix = path.resolve(pos[0]);
const items = opt.list ? JSON.parse(fs.readFileSync(opt.list, 'utf8')).map(i => ({ f: path.resolve(path.dirname(opt.list), i.f), name: i.name || '' }))
  : pos.slice(1).map(f => ({ f: path.resolve(f), name: '' }));
const cols = Number(opt.cols || 4), per = Number(opt.per || cols * 3), start = Number(opt.start || 1), pre = opt.prefix || '';
const labels = opt.labels ? String(opt.labels).split(',') : null;
const W = cols <= 2 ? 872 : cols * 300;
const dark = !!opt.dark;
const mime = f => /\.png$/i.test(f) ? 'image/png' : /\.webp$/i.test(f) ? 'image/webp' : 'image/jpeg';
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const b = await launch();
const p = await b.newPage({ viewport: { width: W + 40, height: 800 }, deviceScaleFactor: 2 });
const outs = [];
for (let s = 0; s * per < items.length; s++) {
  const chunk = items.slice(s * per, s * per + per);
  const figs = chunk.map((c, j) => {
    const k = s * per + j;
    const tag = labels ? (labels[k] ?? '') : pre + (start + k);
    return `<figure><span>${esc(tag)}</span><img src="data:${mime(c.f)};base64,${fs.readFileSync(c.f).toString('base64')}">${c.name ? `<figcaption>${esc(c.name)}</figcaption>` : ''}</figure>`;
  }).join('');
  const bg = dark ? '#2a2b2f' : '#efefec', card = dark ? 'transparent' : '#fff', ink = dark ? '#fff' : '#444';
  const ratio = opt.ratio ? `aspect-ratio:${opt.ratio};object-fit:cover;` : '';
  await p.setContent(`<style>body{margin:0;background:${bg};font:14px -apple-system,system-ui,sans-serif;color:${ink}}#g{padding:16px;width:${W}px}h1{margin:0 0 14px;font-size:28px}.r{display:grid;grid-template-columns:repeat(${cols},1fr);gap:14px;align-items:start}figure{margin:0;position:relative;background:${card};border-radius:12px;padding:5px}img{width:100%;${ratio}display:block;border-radius:9px}span{position:absolute;top:10px;left:10px;background:#e5243b;color:#fff;font-weight:800;font-size:20px;border-radius:999px;padding:0 10px;min-width:36px;height:36px;display:grid;place-items:center;box-shadow:0 0 0 3px #fff}figcaption{font-size:13px;padding:5px 3px 1px}</style><div id="g">${opt.title ? `<h1>${esc(opt.title)}</h1>` : ''}<div class="r">${figs}</div></div>`);
  await p.waitForTimeout(400);
  const f = `${outPrefix}-${s + 1}.jpg`;
  await p.locator('#g').screenshot({ path: f, type: 'jpeg', quality: 80 });
  outs.push(f);
}
await b.close();
console.log(outs.join('\n'));
