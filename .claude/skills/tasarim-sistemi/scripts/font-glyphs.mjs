// Yazı tipinin Türkçe harfleri gerçekten içerdiğini cmap tablosundan doğrular (tahmin değil).
// Kullanım: node font-glyphs.mjs "Onest:wght@400" "Archivo:wdth,wght@125,700" ./yerel.ttf [--chars="ğĞşŞıİöÖüÜçÇâîû"]
//   Google Fonts adı verilirse css2 API'den TTF indirilir (Fontshare için TTF'yi indirip yolunu ver).
// Çıkış 1 = en az bir harf eksik. Lisans ayrıca kontrol edilir (Google Fonts: OFL/Apache; Fontshare: ITF FFL).
import fs from 'node:fs';

const argv = process.argv.slice(2);
const chars = (argv.find(a => a.startsWith('--chars=')) || '--chars=ğĞşŞıİöÖüÜçÇâîû').slice(8);
const specs = argv.filter(a => !a.startsWith('--'));
if (!specs.length) { console.error('kullanım: node font-glyphs.mjs <"Aile:eksen@değer" | dosya.ttf> ... [--chars=...]'); process.exit(2); }

function cmap(buf) {
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  const n = dv.getUint16(4); let off = -1;
  for (let i = 0; i < n; i++) { const r = 12 + i * 16; if (String.fromCharCode(...buf.subarray(r, r + 4)) === 'cmap') off = dv.getUint32(r + 8); }
  if (off < 0) throw new Error('cmap yok (TTF/OTF değil mi? woff2 desteklenmez)');
  const set = new Set(); const nt = dv.getUint16(off + 2);
  for (let i = 0; i < nt; i++) {
    const st = off + dv.getUint32(off + 4 + i * 8 + 4); const fmt = dv.getUint16(st);
    if (fmt === 4) {
      const segX2 = dv.getUint16(st + 6), ends = st + 14, starts = ends + segX2 + 2, deltas = starts + segX2, ranges = deltas + segX2;
      for (let s = 0; s < segX2 / 2; s++) {
        const e = dv.getUint16(ends + s * 2), b = dv.getUint16(starts + s * 2), d = dv.getUint16(deltas + s * 2), ro = dv.getUint16(ranges + s * 2);
        for (let c = b; c <= e && c !== 0xFFFF; c++) {
          let g; if (ro === 0) g = (c + d) & 0xFFFF; else { const p = ranges + s * 2 + ro + (c - b) * 2; g = dv.getUint16(p); if (g) g = (g + d) & 0xFFFF; }
          if (g) set.add(c);
        }
      }
    } else if (fmt === 12) {
      const ng = dv.getUint32(st + 12);
      for (let k = 0; k < ng; k++) { const b = dv.getUint32(st + 16 + k * 12), e = dv.getUint32(st + 20 + k * 12), g = dv.getUint32(st + 24 + k * 12); for (let c = b; c <= e; c++) if (g + c - b) set.add(c); }
    }
  }
  return set;
}

let bad = 0;
for (const spec of specs) {
  let buf;
  if (fs.existsSync(spec)) buf = fs.readFileSync(spec);
  else {
    const css = await (await fetch('https://fonts.googleapis.com/css2?family=' + encodeURIComponent(spec).replace(/%3A/g, ':').replace(/%40/g, '@').replace(/%2C/g, ','), { headers: { 'User-Agent': 'curl/8' } })).text();
    const url = /url\((https:[^)]+\.ttf)\)/.exec(css)?.[1];
    if (!url) { console.log('FAIL', spec, 'Google Fonts\'ta bulunamadı'); bad++; continue; }
    buf = Buffer.from(await (await fetch(url)).arrayBuffer());
  }
  const have = cmap(new Uint8Array(buf));
  const missing = [...chars].filter(c => !have.has(c.codePointAt(0)));
  if (missing.length) bad++;
  console.log(missing.length ? 'FAIL' : 'OK  ', spec, missing.length ? 'eksik: ' + missing.join(' ') : `${chars.length} harf var`);
}
process.exit(bad ? 1 : 0);
