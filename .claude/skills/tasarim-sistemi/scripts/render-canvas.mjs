// Design tuvali artboard'larını (.dc.html) yerelde JPG'ye çizer; support.js ve x-dc betiği atlanır, ds/<ns>/tokens.css satır içi verilir.
// Kullanım: node render-canvas.mjs <canvas-project-dir> <out-dir> <tokens.css> [--width=390] [Board ...]
//   <canvas-project-dir>: canvas.json'ın olduğu klasör. Board: dosya adı, .dc.html'siz (ör. AnaSayfa-B).
import fs from 'node:fs';
import path from 'node:path';
import { launch, args } from './pw.mjs';

const { pos, opt } = args();
if (pos.length < 3) { console.error('kullanım: node render-canvas.mjs <canvas-project-dir> <out-dir> <tokens.css> [--width=390] [Board ...]'); process.exit(2); }
const dir = path.resolve(pos[0]), out = path.resolve(pos[1]), css = fs.readFileSync(pos[2], 'utf8'), only = pos.slice(3);
const width = Number(opt.width || 390);
fs.mkdirSync(out, { recursive: true });
const idx = JSON.parse(fs.readFileSync(path.join(dir, 'canvas.json'), 'utf8'));
const b = await launch();
const p = await b.newPage({ viewport: { width, height: 844 }, deviceScaleFactor: 2 });
for (const name of idx.order) {
  const stem = name.replace(/\.dc\.html$/, '');
  if (only.length && !only.includes(stem)) continue;
  let h = fs.readFileSync(path.join(dir, name), 'utf8');
  h = h.replace(/<script src="\.\/support\.js"><\/script>/, '')
    .replace(/<link rel="stylesheet" href="ds\/[^"\/]+\/tokens\.css">/, () => `<style>${css}</style>`)
    .replace(/<script type="text\/x-dc"[\s\S]*?<\/script>/, '');
  await p.setContent(h, { waitUntil: 'networkidle' });
  await p.evaluate(() => document.fonts.ready);
  await p.waitForTimeout(400);
  const bd = idx.boards[name];
  await p.setViewportSize({ width: bd.w || width, height: bd.h });
  const sw = await p.evaluate(() => document.documentElement.scrollWidth);
  await p.screenshot({ path: path.join(out, stem + '.jpg'), type: 'jpeg', quality: 82, fullPage: true });
  console.log(stem, `${bd.w}x${bd.h}`, sw > (bd.w || width) ? 'YATAY TAŞMA' : '');
}
await b.close();
