// vlad-read frontmatter eşlik vektörleri (T20261128-22). Her vektör: { src, fast, yaml }
//   fast: TS `fastFrontmatter(src)` (undefined → null)
//   yaml: `yaml` core schema sonucu; reddedildiyse, uyarı verdiyse ya da ikilinin JSON alt kümesi dışındaysa null
// Rust testi (native/vlad-read/src/frontmatter.rs) dosyayı include_str! ile okur; tazeliği
// test/vlad-read/frontmatter-vectors.test.ts denetler. Yeniden üretim: `npm run build && node test/vlad-read/gen-frontmatter-vectors.mjs`.
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export const VECTORS_FILE = fileURLToPath(new URL("../../native/vlad-read/testdata/frontmatter-vectors.json", import.meta.url));

const INDEX_KEY = /^(?:0|[1-9][0-9]*)$/;
/** İkilinin `json::parse` alt kümesi: güvenli tamsayı, -0 yok, tek vekil yok, dizin biçimli anahtar yok, `__proto__` yok. */
function inSubset(v) {
  if (v === null || typeof v === "boolean") return true;
  if (typeof v === "number") return Number.isSafeInteger(v) && !Object.is(v, -0);
  if (typeof v === "string") return !/[\ud800-\udfff]/u.test(v);
  if (Array.isArray(v)) return v.every(inSubset);
  if (typeof v === "object" && Object.getPrototypeOf(v) === Object.prototype) {
    return Object.keys(v).every((k) => k !== "__proto__" && !(INDEX_KEY.test(k) && Number(k) < 4294967295) && inSubset(k) && inSubset(v[k]));
  }
  return false;
}

function viaYaml(yaml, src) {
  try {
    const doc = yaml.parseDocument(src, { schema: "core" });
    if (doc.errors.length || doc.warnings.length) return null;
    let complexKey = false; // koleksiyon anahtarı: toJS dizgiye çevirip process uyarısı basar; ikili zaten defer eder
    yaml.visit(doc, { Pair: (_, p) => { if (p.key !== null && !yaml.isScalar(p.key)) complexKey = true; } });
    if (complexKey) return null;
    const v = doc.toJS();
    return v !== null && typeof v === "object" && !Array.isArray(v) && inSubset(v) ? v : null;
  } catch {
    return null;
  }
}

function rng(seed) {
  return () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
}

export function buildVectors(fastFrontmatter, yaml) {
  const srcs = [];
  // 1. test/kb/fast-frontmatter.test.ts el örnekleri
  srcs.push(
    "id: T20261126-25\nproject: vlad\nsession_id: null\ndepends_on: []\ndigested: true\ncount: 12\ntitle: \"VLAD CLI (TS): x\n  normalize, y\"\npath: C:\\dev\\vlad\nq: 'tek'\nstack:\n  - typescript\n  - \"node: 22\"\nroots:\n- /a\n- b c",
    "title: Agent journal;\n  ~64 KiB kırpılmalı\nexperiment:\n  ponytail: off\n  n: 2\n  note: \"a b\"\nfixed_by: T20261102-07",
    "a: 1\na: 2", "a: ~", "a: Null", "a: TRUE", "a: 1.5", "a: 0x1f", "a: 007", "a: .inf", "a: -3", "a: +3", "a: 12345678901234567",
    "a: b: c", "a: x # c", "# c\na: 1", "a: |\n  x", "a: >\n  x", "a: \"x\\ny\"", "a: 'it''s'", "a: [x, y]", "a: {}", "a: &x 1", "a: *x",
    "a: !t x", "a: x\n  y: z", "\"a\": 1", "a:  x\t", "a: \"x\n\n  y\"", "a: 'x\n  y'", "a:\n  -", "a:\n  - [x]", "__proto__: x",
    "a: @x", "a: `x`", "a: %x", "a: -", "a: ? x", "a: \"unterminated", "a: x\n\nb: y", "a: \"x\" y",
    "a: x\n  b: c", "a: x\n  # c", "a: x\n  - y", "a: 1\n  2", "a: null\n  x", "a: x\n\ty", "a:\n  b: 1\n   c: 2", "a:\n  b: 1\n  b: 2",
    "a:\n  b:\n    c: 1", "a:\n  b: 1\n  - c", "a:\n  __proto__: 1", "a:\n  b: x\n    y", "null: x", "a:\n  null: 1",
    "a: x\n  y", "a: x \n  y", "a: x\n\t y", "a: x\n  y\n  z", "a: \"x \n  y \"", "a: \"x\n  y\n  z\"", "a: x\n  y\nb: 1",
    "a:\n  b: 1", "a:\n  b: on\n  c: \"q\"\nd: e", "a:\n  - x\nb:\n  c: 1", "a: x\n  ~y", "a: x\n  1",
  );
  // 1a. değersiz anahtar + sonda boşluk (kabul S3 `worktree: `)
  srcs.push("a: ", "a:   ", "a: \nb: 1", "a: \n  - x", "a: \n- x", "a:  \n  b: 1", "a:\n  b: \n  c: 1", "a:\n  - \n", "a: \n  x", "a: ~\n  x");
  // 1a. Unicode satır/paragraf ayırıcı (T20261128-22: kabul üreteci başlıkları JSON.stringify ile çift tırnaklı yazar)
  for (const c of [String.fromCharCode(0x2028), String.fromCharCode(0x2029)]) {
    srcs.push(`a: "x${c}y"`, `a: 'x${c}y'`, `a: x${c}y`, `a: "${c}"`, `a: "x ${c} "`, `a: "x${c}\n  y"`, `a: "x\n  ${c}y"`, `a: 'x${c}\n  y'`,
      `a:\n  - "x${c}y"`, `a:\n  b: "x${c}"`, `a: "x\\${c}y"`, `a: "x\\L${c}"`, `a${c}: 1`, `a: 1\n${c}`, `a: "q"${c}`, `title: "satır${c}ayırıcı"\nb: null`);
  }
  // 1b. aynı tohumla stringify fuzz'ı ve riskli alfabe fuzz'ı
  {
    const words = "kısa uzun ve: başka 'tırnak' \"çift\" - # ok, [x] {y} %z @w `b` a:b ı İ ş ğ ü ö ç".split(" ");
    const rnd = rng(7);
    for (let n = 0; n < 400; n++) {
      const o = {};
      const keys = 1 + Math.floor(rnd() * 6);
      for (let k = 0; k < keys; k++) {
        const r = rnd();
        const str = Array.from({ length: Math.floor(rnd() * 30) }, () => words[Math.floor(rnd() * words.length)]).join(rnd() < 0.1 ? "  " : " ");
        o[`k${k}`] = r < 0.1 ? null : r < 0.2 ? rnd() < 0.5 : r < 0.3 ? Math.floor(rnd() * 1000) : r < 0.4 ? [str, "x"] : r < 0.45 ? [] : str;
      }
      srcs.push(yaml.stringify(o, { schema: "core" }).replace(/\n$/, ""));
    }
  }
  {
    const pieces = ["a: ", "b: ", "c:", "  ", " ", "\t", "\n", "\n  ", "\n  - ", "\n- ", "x", "ş", "1", "0", "-", ":", "#", "'", "\"", "\\", "[", "]", "{", "}", ",", "~", "null", "true", "|", ">", "&", "*", "!", "%", "@", "`", "?", ".", "e", "İ"];
    const rnd = rng(99);
    for (let n = 0; n < 2500; n++) {
      let src = rnd() < 0.5 ? "a: " : "a:\n  ";
      const len = 1 + Math.floor(rnd() * 12);
      for (let i = 0; i < len; i++) src += pieces[Math.floor(rnd() * pieces.length)];
      srcs.push(src);
    }
  }
  // 2. dar katman: kb yazıcısının (yaml.stringify) iç içe/liste/kaçışlı çıktıları
  {
    const words = ["kısa", "uzun", "a:b", "x: y", "#", "a #b", "'t'", "\"ç\"", "\\", "\\n", "-", "- x", "?", ":", "[x]", "{y}", "`b`", "~", "null", "true", "12", "1.5",
      "0x1f", "é", "😀", "\u0007", "\u0085", "\u00a0", "\u2028", "\t", "\r", "%", "@", "&a", "*a", "!t", "|", ">", "...", "---", "İş", "ğ"];
    const rnd = rng(2026);
    const str = (max) => Array.from({ length: Math.floor(rnd() * max) }, () => words[Math.floor(rnd() * words.length)]).join(rnd() < 0.15 ? "  " : " ");
    const scal = () => {
      const r = rnd();
      return r < 0.08 ? null : r < 0.14 ? rnd() < 0.5 : r < 0.22 ? Math.floor(rnd() * 100000) : r < 0.26 ? [] : str(25);
    };
    for (let n = 0; n < 1500; n++) {
      const o = {};
      const keys = 1 + Math.floor(rnd() * 5);
      for (let k = 0; k < keys; k++) {
        const r = rnd();
        if (r < 0.2) {
          const m = {};
          for (let j = 0; j < 1 + Math.floor(rnd() * 3); j++) m[`m${j}`] = scal();
          o[`k${k}`] = m;
        } else if (r < 0.35) {
          o[`k${k}`] = Array.from({ length: 1 + Math.floor(rnd() * 3) }, () => {
            const m = {};
            for (let j = 0; j < 1 + Math.floor(rnd() * 3); j++) m[`op${j}`] = scal();
            return m;
          });
        } else if (r < 0.45) {
          o[`k${k}`] = Array.from({ length: 1 + Math.floor(rnd() * 3) }, scal);
        } else o[`k${k}`] = scal();
      }
      const lineWidth = rnd() < 0.5 ? 80 : 20 + Math.floor(rnd() * 40);
      const indentSeq = rnd() < 0.5;
      srcs.push(yaml.stringify(o, { schema: "core", lineWidth, indentSeq }).replace(/\n$/, ""));
    }
  }
  // 3. dar katman: elle yazılmış biçimler (kaçış, katlama, girinti sınırları)
  {
    const rnd = rng(31);
    const atoms = [
      "x", "y z", "ş", "\\\"", "\\\\", "\\n", "\\t", "\\/", "\\ ", "\\0", "\\a", "\\e", "\\N", "\\_", "\\L", "\\P", "\\x41", "\\u00e7", "\\U0001F600",
      "\\ud83d\\ude00", "\\ud800", "\\q", "\\", "'", "''", "\"", "#", " #c", ": ", "-", "- ", "? ", ":", "~", "null", "1", " ", "  ", "\n", "\n ", "\n  ",
      "\n   ", "\n\n  ", "\n- ", "\n  - ", "\n  k: ", "\nb: ", "\t", "[]", "[x]", "&a", "!t", "%", "`",
    ];
    const heads = ["a: \"", "a: '", "a: ", "a:\n  b: \"", "a:\n  b: ", "a:\n- \"", "a:\n  - ", "a:\n- k: ", "a:\n  - k: \"", "a:\n  - k: 1\n    m: "];
    for (let n = 0; n < 3000; n++) {
      let src = heads[Math.floor(rnd() * heads.length)];
      const len = 1 + Math.floor(rnd() * 8);
      for (let i = 0; i < len; i++) src += atoms[Math.floor(rnd() * atoms.length)];
      if (src.includes("\"") && rnd() < 0.6) src += "\"";
      if (src.includes("'") && rnd() < 0.6) src += "'";
      if (rnd() < 0.3) src += "\nz: 1";
      srcs.push(src);
    }
  }
  const seen = new Set();
  const out = [];
  for (const src of srcs) {
    if (seen.has(src) || /[\ud800-\udfff]/u.test(src)) continue; // tek vekilli kaynak UTF-8 dosyada olamaz
    seen.add(src);
    const fast = fastFrontmatter(src);
    out.push({ src, fast: fast === undefined ? null : fast, yaml: viaYaml(yaml, src) });
  }
  return out;
}

export function renderVectors(cases) {
  return "[\n" + cases.map((c) => JSON.stringify(c)).join(",\n") + "\n]\n";
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const yaml = await import("yaml");
  const { fastFrontmatter } = await import("../../dist/kb/frontmatter-fast.js");
  const cases = buildVectors(fastFrontmatter, yaml);
  writeFileSync(VECTORS_FILE, renderVectors(cases));
  console.log(`${cases.length} vektör → ${VECTORS_FILE}`);
}
