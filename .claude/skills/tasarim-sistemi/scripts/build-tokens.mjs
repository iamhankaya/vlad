// tokens.json -> tokens.css + WCAG kontrast tablosu (her tema/palet için).
// Kullanım: node build-tokens.mjs <ds-project-dir> [--out=<contrast.md>] [--pairs=<ek-ciftler.json>] [--no-css]
//   <ds-project-dir>: tokens.json'ın olduğu klasör (Design System artifact'ının project/ klasörü).
//   --pairs: ek çiftler [["ön","zemin",eşik,"not"], ...] (uygulamaya özgü kullanım: rozet, avatar...).
// Açık mod: kimliği "-acik" ile biten tema, eksiz kimlikli koyu temanın açık eşidir (koyu ada: glow-deep/glow/scrim üstü koyu eşle ölçülür).
// Çıkış kodu: KALAN çift varsa 1. Son satır "FAIL <n>"; FAIL 0 olmadan yayınlama.
import fs from 'node:fs';
import path from 'node:path';

const pos = process.argv.slice(2).filter(a => !a.startsWith('--'));
const opt = Object.fromEntries(process.argv.slice(2).filter(a => a.startsWith('--')).map(a => { const [k, v] = a.slice(2).split('='); return [k, v ?? true]; }));
if (!pos[0]) { console.error('kullanım: node build-tokens.mjs <ds-project-dir> [--out=contrast.md] [--pairs=ek.json] [--no-css]'); process.exit(2); }
const P = path.resolve(pos[0]);
const T = JSON.parse(fs.readFileSync(path.join(P, 'tokens.json'), 'utf8'));
const themes = T.color.themes.map(t => t.id);
const first = themes[0];
const cval = v => v.replace(/^\{(.+)\}$/, 'var(--$1)');
const tv = (t, th) => typeof t.value === 'string' ? t.value : (t.value[th] ?? t.value[first]);

let css = '/* generated from tokens.json (build-tokens.mjs) */\n';
css += `:root, [data-theme="${first}"] {\n`;
for (const t of T.color.tokens) css += `  --${t.name}: ${cval(tv(t, first))};\n`;
for (const t of T.shadow.tokens) css += `  --${t.name}: ${tv(t, first)};\n`;
css += '}\n';
// Sonraki temalar bütün renk ve gölge tokenlarını yeniden bildirir (yalnız farkları değil):
// koyu ada, açık bir ekranın içine data-theme="<koyu tema>" ile gömülür ve iskelet renklerini de geri almalıdır.
for (const th of themes.slice(1)) {
  css += `[data-theme="${th}"] {\n`;
  for (const t of T.color.tokens) css += `  --${t.name}: ${cval(tv(t, th))};\n`;
  for (const t of T.shadow.tokens) css += `  --${t.name}: ${tv(t, th)};\n`;
  css += '}\n';
}
css += ':root {\n';
for (const fam of Object.keys(T)) {
  if (['version', 'color', 'type', 'shadow'].includes(fam)) continue;
  for (const t of T[fam].tokens) css += `  --${t.name}: ${t.value};\n`;
}
for (const [k, v] of Object.entries(T.type.families)) css += `  --font-${k}: ${v};\n`;
css += '}\n';
for (const g of T.type.groups) for (const s of g.styles) {
  css += `.${s.name} { font-family: var(--font-${s.family ?? g.family}); font-size: ${s.fontSize}; line-height: ${s.lineHeight}; font-weight: ${s.fontWeight};` + (s.letterSpacing ? ` letter-spacing: ${s.letterSpacing};` : '') + ' }\n';
}
if (!opt['no-css']) fs.writeFileSync(path.join(P, 'tokens.css'), css);

// ---- contrast
const hex = h => { h = h.replace('#', ''); return [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16)).concat(h.length === 8 ? [parseInt(h.slice(6, 8), 16) / 255] : [1]); };
const lin = c => { c /= 255; return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4; };
const L = ([r, g, b]) => 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
const cr = (a, b) => { const la = L(a), lb = L(b); return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05); };
const over = (fg, bg) => { const a = fg[3]; return [0, 1, 2].map(i => fg[i] * a + bg[i] * (1 - a)).concat([1]); };
const has = n => T.color.tokens.some(t => t.name === n);
const get = (name, th) => { const t = T.color.tokens.find(t => t.name === name); let v = tv(t, th); const m = /^\{(.+)\}$/.exec(v); return m ? get(m[1], th) : hex(v); };
// [fg, ground, min, note]
const pairs = [
  ...['bg', 'surface-100', 'surface-200', 'surface-300', 'glow-deep', 'glow'].map(g => ['ink', g, 4.5, 'yazı']),
  ...['bg', 'surface-100', 'surface-200', 'surface-300', 'glow-deep'].map(g => ['ink-2', g, 4.5, 'yazı']),
  ...['bg', 'surface-100', 'surface-200'].map(g => ['ink-3', g, 4.5, 'yazı']),
  ['on-ink', 'ink', 4.5, 'ikincil buton etiketi'],
  ...['bg', 'surface-100', 'surface-200', 'surface-300', 'glow-deep', 'accent-soft'].map(g => ['accent', g, 4.5, 'yazı']),
  ['ink', 'accent-soft', 4.5, 'yazı'],
  ['on-accent', 'accent', 4.5, 'ana buton etiketi'],
  ['on-accent', 'accent-pressed', 4.5, 'ana buton etiketi (basılı)'],
  ...['bg', 'surface-100', 'surface-200'].map(g => ['danger', g, 4.5, 'yazı']),
  ...['bg', 'surface-100', 'surface-200'].map(g => ['success', g, 4.5, 'yazı']),
  ...['bg', 'surface-100', 'surface-200'].map(g => ['line-strong', g, 3, 'kenar']),
  ...['bg', 'surface-100', 'surface-200', 'surface-300', 'glow-deep', 'glow'].map(g => ['focus', g, 3, 'odak halkası']),
  ...['bg', 'surface-100'].map(g => ['accent', g, 3, 'dolgu / ikon']),
  ['accent', 'surface-100', 3, 'Profil avatarının seçili halkası (alt menü zemini)'],
  ['accent', 'surface-200', 3, 'okunmamış sohbet rozeti (ikon butonu zemini)'],
  ['accent', 'bg', 3, 'okunmamış sohbet rozeti (ekran zemini)'],
  ['ink', 'surface-300', 4.5, 'avatar baş harfleri'],
  ['ink-3', 'surface-100', 4.5, 'seçili olmayan sekme etiketi'],
  ['on-danger', 'danger', 4.5, 'yıkıcı buton etiketi'],
  ['on-danger', 'danger-pressed', 4.5, 'yıkıcı buton etiketi (basılı)'],
  ['danger', 'surface-300', 3, 'hatalı balon kenarı, Snackbar hata ikonu (yazı değil)'],
  ['success', 'surface-300', 3, 'Snackbar başarı ikonu (yazı değil)'],
  ['ink-3', 'surface-300', 3, 'kapalı Switch topuzu, kilitli onay işareti (yazı değil)'],
  ['glow', 'bg', 3, 'nesne gövdesi (anlam taşımaz, bilgi)'],
].filter(([f, g]) => has(f) && has(g));
if (opt.pairs) pairs.push(...JSON.parse(fs.readFileSync(opt.pairs, 'utf8')));
// ---- mod: kimliği "-acik" ile biten tema açık moddur; koyu eşi aynı kimliğin eksiz halidir.
// Koyu ada: glow-deep, glow ve scrim üstündeki yazı her modda koyu eşin değerleriyle çizilir.
const isLight = th => th.endsWith('-acik');
const dark = th => isLight(th) ? th.slice(0, -5) : th;
const ISLAND = new Set(['glow-deep', 'glow']);
let fail = 0; const rows = [];
for (const th of themes) if (isLight(th) && !themes.includes(dark(th))) { fail++; rows.push(`| ${th} | — | — | — | — | KALIR | koyu eşi yok |`); }
// iskelet değişmezi: palet olmayan renkler bütün koyu temalarda ve bütün açık temalarda aynıdır; ışık renkleri iki modda aynıdır
for (const t of T.color.tokens) {
  const palette = /^Palet/.test(t.usage);
  for (const th of themes) {
    const ref = themes.find(isLight(th) ? isLight : x => !isLight(x));
    if (!palette && tv(t, th) !== tv(t, ref)) { fail++; rows.push(`| ${th} | ${t.name} | — | — | — | KALIR | iskelet rengi ${ref} ile aynı değil |`); }
    if (['glow-deep', 'glow', 'glow-core'].includes(t.name) && tv(t, th) !== tv(t, dark(th))) { fail++; rows.push(`| ${th} | ${t.name} | — | — | — | KALIR | koyu eşiyle aynı değil (koyu ada) |`); }
  }
}
for (const th of themes) for (const [f, g, min, note] of pairs) {
  const island = isLight(th) && ISLAND.has(g);
  const r = cr(get(f, island ? dark(th) : th), get(g, island ? dark(th) : th));
  const ok = r >= min; if (!ok) fail++;
  rows.push(`| ${th} | ${f} | ${g} | ${r.toFixed(2)} | ${min} | ${ok ? 'geçer' : 'KALIR'} | ${note}${island ? ' (koyu ada)' : ''} |`);
}
// açık moda özgü çiftler
for (const th of themes.filter(isLight)) {
  const add = (f, fname, g, gname, min, note) => { const r = cr(f, g); if (r < min) fail++; rows.push(`| ${th} | ${fname} | ${gname} | ${r.toFixed(2)} | ${min} | ${r >= min ? 'geçer' : 'KALIR'} | ${note} |`); };
  const soft = get('glow-soft', th), gl = get('glow', th);
  const edge = [0, 1, 2].map(i => soft[i] * 0.86 + gl[i] * 0.14).concat([1]);
  for (const f of ['ink', 'ink-2', 'accent']) {
    add(get(f, th), f, soft, 'glow-soft', 4.5, 'hale üstü yazı (açık mod)');
    add(get(f, th), f, edge, 'hale en kötü nokta (glow-soft + %14 glow)', 4.5, 'kapak altı yazı (açık mod)');
  }
  add(get('focus', th), 'focus', soft, 'glow-soft', 3, 'odak halkası');
  add(get('focus', th), 'focus', get('accent-soft', th), 'accent-soft', 3, 'odak halkası');
  add(get('on-ink', dark(th)), 'on-ink', get('ink', dark(th)), 'ink', 4.5, 'vurgulu karttaki ikincil buton (koyu ada)');
  for (const g of ['bg', 'surface-100']) add(get('glow-deep', th), 'glow-deep', get(g, th), g, 3, 'vurgulu kartın zeminden ayrılması (bilgi)');
}
// scrim worst cases: ink over scrim over white / over mid image
for (const th0 of themes) {
  const th = dark(th0); // scrim üstü koyu adadır
  const push = r => rows.push(r.replace(`| ${th} |`, `| ${th0} |`));
  const s = get('scrim', th0);
  for (const [nm, base] of [['beyaz görsel', [255, 255, 255, 1]], ['siyah görsel', [0, 0, 0, 1]]]) {
    const g = over(s, base); const r = cr(get('ink', th), g); if (r < 4.5) fail++;
    push(`| ${th} | ink | scrim + ${nm} | ${r.toFixed(2)} | 4.5 | ${r >= 4.5 ? 'geçer' : 'KALIR'} | görsel üstü yazı |`);
  }
  // halo: glow-deep at opacity over bg -> between bg and glow-deep; check ink-2/accent at both ends covered above. glow-core is no-text:
  // kapak kenarı ışığı: yazının durduğu en yakın noktada (space-8) glow'un en çok %14'ü glow-deep'e karışır (44px bulanıklık, 24px'te %14; 32px'te daha az)
  const gd = get('glow-deep', th), gl = get('glow', th); const mix = [0, 1, 2].map(i => gd[i] * 0.86 + gl[i] * 0.14).concat([1]);
  if (!isLight(th0)) for (const f of ['ink', 'ink-2', 'accent']) { const r = cr(get(f, th), mix); if (r < 4.5) fail++; push(`| ${th} | ${f} | hale en kötü nokta (glow-deep + %14 glow) | ${r.toFixed(2)} | 4.5 | ${r >= 4.5 ? 'geçer' : 'KALIR'} | kapak altı yazı |`); }
  push(`| ${th} | ink | glow-core | ${cr(get('ink', th), get('glow-core', th)).toFixed(2)} | — | yazı konmaz | bilgi: çekirdek üstüne yazı yasak |`);
  push(`| ${th} | on-accent | glow-core | ${cr(get('on-accent', th), get('glow-core', th)).toFixed(2)} | — | yazı konmaz | bilgi |`);
}
const out = '| tema | ön | zemin | oran | eşik | sonuç | not |\n|---|---|---|---|---|---|---|\n' + rows.join('\n');
if (opt.out) fs.writeFileSync(opt.out, out + '\n');
console.log(out); console.log('FAIL', fail);
process.exit(fail ? 1 : 0);
