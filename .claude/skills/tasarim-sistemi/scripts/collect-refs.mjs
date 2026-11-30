// Zevk toplama için referans ekran indirir (Refero uygulama ekranları ya da Dribbble shot'ları).
// Kullanım:
//   node collect-refs.mjs refero <out-dir> "home dashboard" "library collection" ... [--per=10]
//   node collect-refs.mjs dribbble <out-dir> dark-mobile-app tracker-app-dark ... [--per=7]
// Çıktı: <out-dir>/NN.jpg + <out-dir>/items.json ([{f,name,q}]); paftayı contact-sheet.mjs --list=<out-dir>/items.json ile üret.
// Notlar: Refero kartları 1600px görünümde ızgaradan kırpılır (sayfa düzeni değişirse kırpma kayar: ilk paftaya bak).
// Dribbble'da reklamlı (data-boost) shot'lar atlanır; görsel URL'si tembel yüklendiği için outerHTML'den regex ile alınır.
// Görseller üçüncü tarafındır: yalnız seçim için; artifact'a, repoya, kb'ye girmez.
import fs from 'node:fs';
import path from 'node:path';
import { launch, args } from './pw.mjs';

const { pos, opt } = args();
const [src, outDir, ...queries] = pos;
if (!['refero', 'dribbble'].includes(src) || !outDir || !queries.length) { console.error('kullanım: node collect-refs.mjs refero|dribbble <out-dir> <sorgu ...> [--per=N]'); process.exit(2); }
const OUT = path.resolve(outDir); fs.mkdirSync(OUT, { recursive: true });
const b = await launch();
const seen = new Set(); const out = [];
const name = () => `${String(out.length + 1).padStart(2, '0')}.jpg`;

if (src === 'refero') {
  const per = Number(opt.per || 10);
  const p = await b.newPage({ viewport: { width: 1600, height: 1350 }, deviceScaleFactor: 2 });
  for (const q of queries) {
    await p.goto('https://refero.design/apps/search?query=' + encodeURIComponent(q), { waitUntil: 'networkidle', timeout: 45000 }).catch(() => {});
    await p.waitForTimeout(4000);
    const nn = p.getByText('Not now'); if (await nn.count()) await nn.first().click().catch(() => {});
    await p.waitForTimeout(800);
    const txt = await p.evaluate(() => document.body.innerText);
    const names = txt.split(/Screens\n/).slice(-1)[0].split('\n').map(s => s.trim()).filter(s => s && s !== 'New').slice(0, 10);
    let n = 0;
    for (let i = 0; i < Math.min(10, per); i++) {
      const nm = names[i] || '?';
      if (seen.has(nm)) continue; seen.add(nm);
      const col = i % 5, row = Math.floor(i / 5);
      const f = name();
      await p.screenshot({ path: path.join(OUT, f), type: 'jpeg', quality: 70, clip: { x: 315 + col * 250, y: 145 + row * 575, width: 240, height: 512 } });
      out.push({ f, name: nm, q }); n++;
    }
    console.log(q, n);
  }
} else {
  const per = Number(opt.per || 7);
  const p = await b.newPage({ viewport: { width: 1400, height: 2400 }, userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36' });
  for (const q of queries) {
    await p.goto('https://dribbble.com/search/' + encodeURIComponent(q), { waitUntil: 'domcontentloaded', timeout: 45000 }).catch(() => {});
    await p.waitForTimeout(4000);
    const shots = await p.$$eval('div[id^="screenshot-"]', ds => ds.filter(d => !d.hasAttribute('data-boost')).map(d => {
      const m = d.outerHTML.match(/https:\/\/cdn\.dribbble\.com\/userupload\/[^"' ?,]+\.(?:jpg|jpeg|png|webp|gif)/);
      const t = d.querySelector('img')?.alt || '';
      return { src: m && m[0], title: t };
    }).filter(s => s.src));
    let n = 0;
    for (const s of shots) {
      if (n >= per) break;
      if (seen.has(s.src)) continue; seen.add(s.src);
      const r = await fetch(s.src + '?resize=800x600&vertical=center').catch(() => null); if (!r?.ok) continue;
      const f = name();
      fs.writeFileSync(path.join(OUT, f), Buffer.from(await r.arrayBuffer()));
      out.push({ f, name: s.title.slice(0, 50), q }); n++;
    }
    console.log(q, shots.length, n);
  }
}
fs.writeFileSync(path.join(OUT, 'items.json'), JSON.stringify(out, null, 1));
console.log('TOTAL', out.length, path.join(OUT, 'items.json'));
await b.close();
