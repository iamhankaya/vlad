#!/usr/bin/env node
// T20261128-21 (kabul, D-vlad-094): vlad-read Rust ikilisi ↔ TS CLI eşlik koşucusu (push-guard-diff deseni).
// Sözleşme: native/vlad-read/contract.json + docs/superpowers/specs/2026-11-28-vlad-read-contract.md; senaryolar spec T20261128-19 S1–S15.
//
//   npm run build && node scripts/build-native.mjs vlad-read
//   node scripts/vlad-read-diff.mjs [--count 2000] [--seed 1] [--jobs 6] [--only S1,S4,R] [--verbose]
//                                   [--real-kb <kb-dizini>] [--bench <n>] [--bench-assert]
//
// Her vaka aynı argv + ortamla iki tarafa verilir: TS = `node dist/cli.js`, RS = dist/bin/vlad-read (VLAD_READ_BIN ile değişir).
// İki ayrı denetim:
//   1. FARK: çıkış kodu ve stdout bayt bayt aynı olmalı (stderr karşılaştırılmaz; RS'te VLAD_READ_TRACE=1).
//   2. BEKLENTİ: vakanın sözleşmeye göre beklenen yolu. `native` = ikili defer ETMEMELİ (aksi halde iskelet her şeyi defer
//      ederek FARK'ı bedavaya geçerdi); `defer:[kodlar]` = ikili defer etmeli ve trace kodu kümede olmalı; `any` = yalnız FARK.
//      Defer tespiti trace'e güvenmez: RS'e VLAD_READ_NODE olarak bir sarmalayıcı verilir; sarmalayıcı çağrıldıysa defer olmuştur
//      (trace satırı yoksa ayrıca "trace" protokol hatası). Türetilmiş kural: TS `task list` çıktısında warnings boş değilse
//      ikili hep [] yazdığı için defer ZORUNLUdur.
//   Ortam kaynaklı defer: status'ta `disk`/`emulator` (statvfs eşiği, makinede emülatör) kabul edilir; bu makinenin durumudur.
//
// Gerçek kaynak koruması: her şey realpath'i doğrulanmış mkdtemp kökünde; HOME da oraya çevrilir; çıkışta yalnız o kök silinir.
// --real-kb verilen dizin KOPYALANIR (.git hariç) ve kopya üzerinde koşulur; kopyanın (yol → mtime/boyut) özeti koşu öncesi/sonrası
// aynı olmalı (S11: okuma yolu yazmaz). Gerçek kb'ye yalnız okuma (kopyalama) yapılır.
// Saat: VLAD_TEST_NOW betik başındaki saatten türetilir (göreli; sabit takvim tarihi yok). --bench süre eşiği yalnız --bench-assert ile.
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, cpSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, renameSync, rmSync, symlinkSync, unlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const contract = JSON.parse(readFileSync(join(root, "native", "vlad-read", "contract.json"), "utf8"));
const CODES = new Set(contract.defer.codes);
const TS = join(root, "dist", "cli.js");
const RS = process.env.VLAD_READ_BIN || join(root, "dist", "bin", process.platform === "win32" ? "vlad-read.exe" : "vlad-read");
const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const COUNT = Number(arg("--count", "2000"));
const SEED = Number(arg("--seed", "1"));
const JOBS = Number(arg("--jobs", "6"));
const ONLY = arg("--only", "") ? new Set(arg("--only", "").split(",")) : null;
const REAL_KB = arg("--real-kb", "");
const BENCH = Number(arg("--bench", "0"));
const BENCH_ASSERT = process.argv.includes("--bench-assert");
const VERBOSE = process.argv.includes("--verbose");
const want = (s) => !ONLY || ONLY.has(s);

if (process.platform === "win32") { console.error("vlad-read-diff: Windows'ta koşmaz (sh sarmalayıcı); Windows işçisi zaten forward ile TS yolunda"); process.exit(2); }
for (const f of [TS, RS]) if (!existsSync(f)) { console.error(`eksik: ${f} (önce npm run build && node scripts/build-native.mjs vlad-read)`); process.exit(1); }

// --- tohumlu PRNG (mulberry32) ---
let s = SEED >>> 0;
const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const int = (a, b) => a + Math.floor(rnd() * (b - a + 1));
const shuffle = (a) => { const x = [...a]; for (let i = x.length - 1; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [x[i], x[j]] = [x[j], x[i]]; } return x; };

// --- geçici kök ---
const tmpReal = realpathSync(tmpdir());
const base = realpathSync(mkdtempSync(join(tmpdir(), "vlad-read-diff-")));
if (!base.startsWith(tmpReal + "/")) throw new Error(`geçici dizin dışı: ${base}`);
const cleanup = () => { try { if (realpathSync(base).startsWith(tmpReal + "/")) rmSync(base, { recursive: true, force: true }); } catch {} };
process.on("exit", cleanup);
const P = (...x) => join(base, ...x);
const FAKE_HOME = P("home"); mkdirSync(FAKE_HOME);
// defer tespiti: VLAD_READ_NODE sarmalayıcısı işaret dosyasına yazar, sonra gerçek node'u çalıştırır
const WRAP = P("node-wrap.sh");
writeFileSync(WRAP, `#!/bin/sh\n[ -n "$VLAD_READ_DIFF_MARK" ] && echo x >> "$VLAD_READ_DIFF_MARK"\nexec ${JSON.stringify(process.execPath)} "$@"\n`);
chmodSync(WRAP, 0o755);
// İki taraf da aynı dar PATH'le koşar: node PATH'te YOK. Doğru ikili node'u yalnız VLAD_READ_NODE (sarmalayıcı) ile çağırır;
// sarmalayıcıyı atlayıp PATH'teki node'a giden (gizli defer) ikili burada çalışamaz ve FARK olarak yakalanır.
// TS tarafı node'u process.execPath ile çağırır; alt süreçleri (ps, launchctl, git) /bin ve /usr/bin'den gelir.
const SAFE_PATH = "/usr/bin:/bin:/usr/sbin:/sbin";
const nodeOnSafePath = SAFE_PATH.split(":").some((d) => existsSync(join(d, "node")));
// yazma yollu argv (status --summary/--hook/işaretlemeli) için: defer olur ama TS çalışmaz (kb'ye yazmasın); çıktı boş
const NOP = P("node-nop.sh");
writeFileSync(NOP, `#!/bin/sh\n[ -n "$VLAD_READ_DIFF_MARK" ] && echo x >> "$VLAD_READ_DIFF_MARK"\nexit 0\n`);
chmodSync(NOP, 0o755);

const NOW = Math.floor(Date.now() / 60_000) * 60_000; // dakika başı: idle_minutes sınırı iki tarafta aynı
const iso = (ms, off = "+03:00") => {
  const sign = off[0] === "-" ? -1 : 1; const [hh, mm] = off === "Z" ? [0, 0] : off.slice(1).split(":").map(Number);
  const d = new Date(ms + sign * (hh * 60 + mm) * 60_000);
  return `${d.toISOString().slice(0, 19)}${off === "Z" ? "Z" : off}`;
};

// --- dünya (VLAD_HOME + kb) üretimi ---
const STATES = contract.output.statusCounts;
const ROLES = readdirSync(join(root, "roles")).filter((f) => f.endsWith(".md")).map((f) => f.slice(0, -3));
const PROJECTS = ["alpha", "legacy", "beta", "çğü-proje"];
const TITLES = ["Basit başlık", "Çğüşöı İĞÜŞÖ büyük", "a: b iki nokta", "# yorum değil", 'tırnak "iç" var', "ters \\ bölü", "çift \\\\ ters", "emoji 😀 ve 𝔘",
  "tab\tiçerir", "  baş boşluk", "sonda boşluk ", "yes", "on", "null", "123", "true", "-", "[köşeli]", "{süslü}", "%yüzde", "@at", "`ters tırnak`", "a #b",
  "satır ayırıcı", "kontrol \u0001 karakteri", "</script>", "'tek'", "çok   boşluk", "Ünicode NFC é ve NFD é", "uzun ".repeat(60).trim()];
// denetim karakteri, satır/paragraf ayırıcı (U+2028/9) ya da ters bölü → çift tırnak (kaynakta ham U+2028 olmasın diye kod noktasıyla)
const SPECIAL = new RegExp(`[\\u0000-\\u001f${String.fromCharCode(0x2028, 0x2029)}\\\\]`);
const plainSafe = (v) => /^[A-Za-zÇĞİÖŞÜçğıöşü][A-Za-zÇĞİÖŞÜçğıöşü0-9 ._()-]*[A-Za-zÇĞİÖŞÜçğıöşü0-9)]$/.test(v) && !/^(yes|no|on|off|true|false|null|y|n)$/i.test(v);
function str(v) {
  const r = rnd();
  if (plainSafe(v) && r < 0.5) return v;
  /* (kaldırıldı) [\u0000-\u001f  */
  if (!SPECIAL.test(v) && r < 0.75) return `'${v.replace(/'/g, "''")}'`;
  return JSON.stringify(v); // YAML çift tırnak: \\ \" \t \u00XX kaçışları (2. katman)
}
const nul = () => pick(["null", "null", "null", "~", ""]);
const idOf = (d, n) => `T2026${String(d).padStart(4, "0")}-${String(n).padStart(pick([2, 2, 2, 3]), "0")}`;

/** Tek görev dosyası. fm: alan → YAML satır(lar)ı; sıra karıştırılabilir (status active'de spread sırası korunur). */
function taskFile(t, o = {}) {
  const L = [];
  const put = (k, v) => L.push(v.startsWith("\n") ? `${k}:${v}` : v === "" ? `${k}:` : `${k}: ${v}`);
  const fields = [
    ["id", t.id], ["project", str(t.project)], ["title", str(t.title)], ["kind", t.kind], ["state", t.state], ["autonomy", t.autonomy],
    ["branch", t.branch ? str(t.branch) : nul()], ["worktree", t.worktree ? str(t.worktree) : nul()], ["session_id", nul()],
    ["created", t.created], ["updated", t.updated], ["error", t.error ? str(t.error) : nul()],
  ];
  if (t.digested) fields.push(["digested", t.digested]);
  fields.push(["role", t.role ? t.role : nul()], ["parent", t.parent ?? nul()]);
  fields.push(["depends_on", t.deps.length ? `\n${t.deps.map((d) => `${pick(["  ", ""])}- ${d}`).join("\n")}` : "[]"]);
  fields.push(["phase", t.phase ? str(t.phase) : nul()]);
  if (t.model) { fields.push(["model", t.model]); if (t.model === "opus" || rnd() < 0.3) fields.push(["model_reason", str("gerekçe: test")]); }
  if (t.machine) fields.push(["machine", t.machine]);
  if (t.experiment) fields.push(["experiment", `\n  ponytail: ${t.experiment}`]);
  if (t.released) fields.push(["released_ops", `\n${t.released.map((r) => `  - machine: ${r.machine}\n    op: ${str(r.op)}`).join("\n")}`]);
  if (t.gate) fields.push(["last_green_gate", `\n  head: ${"abcdef0123".repeat(4)}\n  target: ${t.gate}\n  at: ${t.updated}`]);
  for (const [k, v] of o.shuffle ? shuffle(fields) : fields) put(k, v);
  if (o.extraLines) L.push(...o.extraLines);
  let body = "\n## Tanım\nx\n\n## Kabul kriterleri\n\n## Bağlam\n\n## İlerleme\n";
  for (const l of t.logs) body += `${l}\n`;
  body += "\n## Sorular\n\n## Kapanış raporu\n";
  let text = `---\n${L.join("\n")}\n---\n${body}`;
  if (o.crlf) text = text.replace(/\n/g, "\r\n");
  if (o.bom) text = `﻿${text}`;
  return text;
}
function genTask(w, id, parent, phase) {
  const created = NOW - int(60, 40 * 24 * 60) * 60_000;
  const updated = rnd() < 0.15 ? created : Math.min(NOW - int(0, 3 * 24 * 60) * 60_000, created + int(0, 10 * 24 * 60) * 60_000);
  const off = pick(["+03:00", "+03:00", "Z", "+00:00", "-05:30"]);
  const t = {
    id, project: parent ? parent.project : pick(PROJECTS), title: pick(TITLES), kind: parent ? pick(["dev", "dev", "research"]) : pick(["dev", "dev", "research"]),
    state: pick(STATES), autonomy: pick(["plan", "commit", "pr"]), branch: rnd() < 0.5 ? `vlad/${id}` : null, worktree: rnd() < 0.3 ? `/tmp/wt/${id}` : null,
    created: iso(created, off), updated: iso(updated, off), error: rnd() < 0.1 ? "hata: x" : null,
    digested: rnd() < 0.3 ? iso(updated, off) : null, role: rnd() < 0.5 ? pick(ROLES) : null, parent: parent?.id ?? null, deps: [], phase: phase ?? null,
    model: rnd() < 0.3 ? pick(["haiku", "sonnet", "opus"]) : null, machine: rnd() < 0.2 ? pick(["mac", "windows"]) : null,
    experiment: rnd() < 0.05 ? pick(["on", "off"]) : null, released: rnd() < 0.05 ? [{ machine: "mac", op: "op-1" }, { machine: "windows", op: "op 2: x" }] : null,
    gate: rnd() < 0.05 ? pick(["task", "integration"]) : null, logs: [],
  };
  // ## İlerleme: son boş olmayan satır last_log; boş bölüm, sonda boşluk, eşit damgalar
  const n = int(0, 4);
  for (let i = 0; i < n; i++) t.logs.push(pick([`- ${t.updated} ilerleme ${i}`, `- ${t.updated} çğü "tırnak" \\ ${i}`, "", "   ", `- ${t.updated} son satır sonda boşluk   `]));
  if (w.tieUpdated && ["running", "blocked"].includes(t.state)) t.updated = w.tieUpdated; // S10: eşit idle süreleri (kararlı sıra)
  return t;
}

let worldN = 0;
/**
 * Dünya: kb-mini + üretilmiş görevler (+ pipeline'lar, arşiv ayları) + şema/roller; config `{}` (machines yok).
 * exp: { list, idle, status } → "native" | ["native", kodlar...] (biri) | {defer:[kodlar]} | "any".
 */
function makeWorld(kind = "clean", o = {}) {
  const h = P(`w${worldN++}-${kind}`);
  cpSync(join(root, "test", "fixtures", "kb-mini", "kb"), join(h, "kb"), { recursive: true });
  for (const d of ["logs", "inbox/processed", "journal", "tasks/archive/2026-10", "tasks/archive/2026-11"]) mkdirSync(join(h, "kb", d), { recursive: true });
  cpSync(join(root, "schemas"), join(h, "schemas"), { recursive: true });
  cpSync(join(root, "roles"), join(h, "roles"), { recursive: true });
  writeFileSync(join(h, "vlad.config.json"), o.config ?? "{}\n");
  const w = { home: h, kind, tasks: [], pipelines: [], env: {}, exp: { list: "native", idle: "native", status: ["native", "disk", "emulator"] }, tieUpdated: o.tie ? iso(NOW - 45 * 60_000) : null };
  const tdir = join(h, "kb", "tasks");
  const write = (t, sub = "", fo = {}) => { writeFileSync(join(tdir, sub, `${t.id}.md`), taskFile(t, fo)); w.tasks.push(t); };
  let day = int(1001, 1128);
  const nPipes = o.pipelines ?? int(0, 4);
  for (let p = 0; p < nPipes; p++) {
    const pid = idOf(day, int(10, 99));
    const pipe = { ...genTask(w, pid), kind: "pipeline", parent: null, state: pick(["running", "running", "awaiting_approval", "done"]) };
    write(pipe, rnd() < 0.2 ? "archive/2026-11" : "", { shuffle: o.shuffle && rnd() < 0.5 });
    w.pipelines.push(pipe);
    const phases = shuffle(["spec", "sözleşme", "kabul", "uygulama", "doğrulama"]).slice(0, int(1, 5));
    let prev = null;
    for (const ph of phases) {
      const ft = genTask(w, idOf(day, int(100, 999)), pipe, ph);
      if (prev && rnd() < 0.6) ft.deps.push(prev.id);
      write(ft, "", { shuffle: o.shuffle && rnd() < 0.5, crlf: o.crlf && rnd() < 0.5, bom: o.bom && rnd() < 0.5 });
      prev = ft;
    }
    day++;
  }
  const n = o.tasks ?? int(3, 30);
  for (let i = 0; i < n; i++) {
    const t = genTask(w, idOf(int(1001, 1128), int(10, 999)));
    if (w.tasks.length && rnd() < 0.2) t.deps.push(pick(w.tasks).id);
    write(t, rnd() < 0.25 ? pick(["archive/2026-10", "archive/2026-11"]) : "", { shuffle: o.shuffle && rnd() < 0.5, crlf: o.crlf && rnd() < 0.5, bom: o.bom && rnd() < 0.5 });
  }
  // inbox / bulgular (status alanları): biri açık yüksek önem
  for (let i = 0; i < int(0, 3); i++) writeFileSync(join(h, "kb", "inbox", `${iso(NOW - i * 3600_000, "Z").replace(/:/g, "-").slice(0, 19)}-r${i}.md`), "# Oturum raporu\nbeta: rapor\n");
  if (rnd() < 0.5) writeFileSync(join(h, "kb", "findings", "F-beta-001.md"), `---\nid: F-beta-001\nproject: beta\nseverity: ${pick(["kritik", "yüksek", "orta"])}\nstate: open\nsource_task: null\ntitle: açık bulgu\ncreated: ${iso(NOW - 86400_000)}\nupdated: ${iso(NOW - 86400_000)}\n---\n\n## Ayrıntı\nx\n`);
  return w;
}
/** Dünyaya tek kusurlu görev dosyası ekler (bir kusur tüm argv'yi etkiler: TS her dosyayı okur → ikili defer etmeli). */
function addRawTask(w, name, content, sub = "") { writeFileSync(join(w.home, "kb", "tasks", sub, name), content); }
const rawFront = (lines) => `---\n${lines.join("\n")}\n---\n\n## İlerleme\n- x\n`;
const baseLines = (id, extra = {}) => {
  const m = { id, project: "alpha", title: "kusurlu", kind: "dev", state: "running", autonomy: "commit", created: iso(NOW - 86400_000), updated: iso(NOW - 3600_000), ...extra };
  return Object.entries(m).filter(([, v]) => v !== undefined).map(([k, v]) => (v.startsWith("\n") ? `${k}:${v}` : `${k}: ${v}`));
};

// --- argv üretimi ---
function listArgv(w, valid = true) {
  const parts = [["--json"]];
  if (rnd() < 0.4) parts.push(["--state", shuffle(STATES).slice(0, int(1, 3)).join(",")]);
  if (rnd() < 0.3) parts.push(["--project", pick([...PROJECTS, "yok"])]);
  if (rnd() < 0.5 && w.pipelines.length) parts.push(["--parent", pick(w.pipelines).id]);
  if (rnd() < 0.2) parts.push(["--undigested"]);
  if (rnd() < 0.3) parts.push(["--limit", String(int(1, 40))]);
  if (rnd() < 0.1 && parts.length > 1) parts.push(parts[int(1, parts.length - 1)]); // yinelenen bayrak: son kazanır
  let flat = shuffle(parts).flatMap((p) => (p.length === 2 && rnd() < 0.2 ? [`${p[0]}=${p[1]}`] : p));
  if (!valid) flat = mutateArgv(flat);
  return ["task", "list", ...flat];
}
function idleArgv(valid = true) {
  let a = ["--json"];
  if (rnd() < 0.7) {
    const m = String(pick([0, 1, 30, 45, 60, 1440, int(0, 5000)]));
    const pair = rnd() < 0.2 ? [`--minutes=${m}`] : ["--minutes", m];
    a = rnd() < 0.5 ? [...pair, "--json"] : ["--json", ...pair];
  }
  if (!valid) a = mutateArgv(a);
  return ["task", "idle", ...a];
}
// mutasyon --no-mark'ı hiç düşürmez: alt küme dışı status da yazmayan yolda kalır (TS'i güvenle koşabiliriz)
const statusArgv = (valid = true) => { const a = rnd() < 0.5 ? ["--json", "--no-mark"] : ["--no-mark", "--json"]; return ["status", ...(valid ? a : mutateArgv(a))]; };
/** Sözleşme alt kümesi dışına iten mutasyonlar (her biri argv defer'i). */
function mutateArgv(a) {
  const m = pick(["full", "fields", "nojson", "help", "pos", "short", "empty", "dash", "lim0", "lim01", "limneg", "limx", "unk"]);
  switch (m) {
    case "full": return [...a, "--full"];
    case "fields": return [...a, "--fields", "id,state"];
    case "nojson": return a.filter((x) => x !== "--json");
    case "help": return [...a, "--help"];
    case "pos": return [...a, "fazla"];
    case "short": return [...a, "-h"];
    case "empty": return [...a, "--project", ""];
    case "dash": return [...a, "--project", "-x"];
    case "lim0": return [...a, "--limit", "0"];
    case "lim01": return [...a, "--limit", "01"];
    case "limneg": return [...a, "--limit", "-1"];
    case "limx": return [...a, "--limit", "x"];
    default: return [...a, "--bilinmeyen"];
  }
}

// --- çalıştırma ---
let markN = 0;
function run(bin, argv, env, nodeShim = WRAP) {
  return new Promise((res) => {
    const mark = P("marks", `m${markN++}`);
    const full = { PATH: SAFE_PATH, HOME: FAKE_HOME, TMPDIR: process.env.TMPDIR ?? "/tmp", VLAD_TEST_GUARD: "1", ...env };
    const isRs = bin === "rs";
    if (isRs) Object.assign(full, { VLAD_READ_TRACE: "1", VLAD_READ_NODE: nodeShim, VLAD_READ_DIFF_MARK: mark });
    const p = isRs ? spawn(RS, argv, { env: full, cwd: base }) : spawn(process.execPath, [TS, ...argv], { env: full, cwd: base });
    const out = [], err = [];
    p.stdout.on("data", (d) => out.push(d)); p.stderr.on("data", (d) => err.push(d));
    const t = setTimeout(() => p.kill("SIGKILL"), 60_000);
    p.on("error", (e) => { clearTimeout(t); res({ code: `spawn:${e.code}`, out: "", err: String(e), deferred: false }); });
    p.on("close", (code, sig) => {
      clearTimeout(t);
      const errS = Buffer.concat(err).toString("utf8");
      const deferred = isRs && existsSync(mark);
      const tm = /^vlad-read defer: ([a-z0-9_]+)(?:: |$)/m.exec(errS);
      res({ code: code ?? `sig:${sig}`, out: Buffer.concat(out).toString("latin1"), err: errS, deferred, trace: tm ? tm[1] : null });
    });
  });
}
mkdirSync(P("marks"));

/** Beklenti biçimi: "native" | "any" | {defer:[...]} | [seçenekler] ("native" ve/veya kodlar). */
function judge(exp, ts, rs, argv) {
  const errs = [];
  if (ts.code !== rs.code) errs.push(`çıkış ${ts.code} ≠ ${rs.code}`);
  if (ts.out !== rs.out) errs.push("stdout farklı");
  if (rs.deferred && !rs.trace) errs.push("trace: defer oldu ama VLAD_READ_TRACE satırı yok");
  if (rs.trace && !CODES.has(rs.trace)) errs.push(`trace: sözleşme dışı kod ${rs.trace}`);
  if (rs.trace === "panic") errs.push("panic → defer (fail-safe çalıştı ama ikilide hata var)");
  // türetilmiş: TS task list warnings doluysa ikili ([] yazar) defer etmek zorunda
  if (argv[0] === "task" && argv[1] === "list" && ts.code === 0) {
    try { if (JSON.parse(Buffer.from(ts.out, "latin1").toString("utf8")).warnings?.length && !rs.deferred) errs.push("TS warnings dolu ama ikili defer etmedi"); } catch {}
  }
  const got = rs.deferred ? rs.trace ?? "?" : "native";
  const ok = exp === "any" ? true : exp === "native" ? got === "native" : Array.isArray(exp) ? exp.includes(got) : rs.deferred && exp.defer.includes(rs.trace);
  if (!ok) errs.push(`beklenti ${JSON.stringify(exp)}, olan ${got}`);
  return errs;
}

const cases = []; // { sc, w, argv, env, exp, nop? }
const add = (sc, w, argv, exp, o = {}) => { if (want(sc)) cases.push({ sc, w, argv, env: { VLAD_HOME: w.home, VLAD_TEST_NOW: String(NOW), ...w.env, ...(o.env ?? {}) }, exp, nop: o.nop }); };
const expFor = (w, argv) => (argv[0] === "status" ? w.exp.status : argv[1] === "idle" ? w.exp.idle : w.exp.list);

// S1: pipeline fazları --parent
{ const w = makeWorld("pipes", { pipelines: 4, tasks: 12 });
  for (const p of w.pipelines) add("S1", w, ["task", "list", "--parent", p.id, "--json"], "native");
  add("S1", w, ["task", "list", "--json", "--parent", w.pipelines[0].id], "native");
  add("S1", w, ["task", "list", "--json", `--parent=${w.pipelines[1].id}`], "native");
  add("S1", w, ["task", "list", "--json", "--parent", "T20990101-01"], "any"); // olmayan çatı: TS ne diyorsa
}
// S2: filtreler, kombinasyonlar, yinelenen bayrak, geçersiz --limit (argv defer)
{ const w = makeWorld("filters", { pipelines: 2, tasks: 30 });
  for (const a of [["--json"], ["--json", "--state", "running,blocked"], ["--json", "--state", "done"], ["--json", "--project", "alpha"], ["--json", "--project", "çğü-proje"],
    ["--json", "--undigested"], ["--json", "--limit", "5"], ["--json", "--limit", "1"], ["--json", "--limit", "999999"], ["--json", "--state", "running,blocked", "--project", "alpha", "--limit", "3"],
    ["--json", "--undigested", "--state", "done,failed,cancelled"], ["--json", "--limit", "3", "--limit", "7"], ["--json", "--state=awaiting_approval"], ["--limit", "2", "--json"]])
    add("S2", w, ["task", "list", ...a], "native");
  for (const a of [["--json", "--limit", "0"], ["--json", "--limit", "-1"], ["--json", "--limit", "01"], ["--json", "--limit", "x"], ["--json", "--limit", "1".repeat(16)]])
    add("S2", w, ["task", "list", ...a], { defer: ["argv"] });
  for (const a of [["--json", "--state", "bogus"], ["--json", "--state", "running,,blocked"], ["--json", "--project", "yok"]]) add("S2", w, ["task", "list", ...a], "any");
}
// S3: 2. katman YAML (\\ kaçışlı çift tırnak, experiment iç içe map, released_ops map listesi, last_green_gate) → native
{ const w = makeWorld("yaml2", { pipelines: 1, tasks: 4 });
  addRawTask(w, "T20261120-13.md", rawFront(baseLines("T20261120-13", { title: '"ters \\\\ bölü \\"tırnak\\" \\t sekme \\u00e7"' })));
  addRawTask(w, "T20261103-23.md", rawFront(baseLines("T20261103-23", { experiment: "\n  ponytail: on" })), "archive/2026-11");
  addRawTask(w, "T20261105-32.md", rawFront(baseLines("T20261105-32", { released_ops: "\n  - machine: mac\n    op: op-1\n  - machine: windows\n    op: \"op: 2\"" })), "archive/2026-11");
  addRawTask(w, "T20261105-33.md", rawFront(baseLines("T20261105-33", { last_green_gate: `\n  head: ${"0123456789abcdef0123".repeat(2)}\n  target: integration\n  at: ${iso(NOW)}` })));
  addRawTask(w, "T20261105-34.md", rawFront(baseLines("T20261105-34", { branch: "~", worktree: "", depends_on: "\n- T20261105-33\n- T20261120-13" })));
  for (const a of [["task", "list", "--json"], ["task", "list", "--json", "--state", "running"], ["task", "idle", "--minutes", "0", "--json"]]) add("S3", w, a, "native");
  add("S3", w, ["status", "--json", "--no-mark"], w.exp.status);
}
// S4: 2. katman dışı YAML → defer yaml (şemaya da takılabilen float/hex/oktal için schema da kabul)
for (const [name, extra, codes] of [
  ["anchor", { title: "&a başlık" }, ["yaml"]], ["alias", { title: "&a x", phase: "*a" }, ["yaml"]], ["tag", { title: "!!str başlık" }, ["yaml"]],
  ["flowmap", { experiment: "{ponytail: on}" }, ["yaml"]], ["flowlist", { depends_on: "[T20261105-01]" }, ["yaml"]],
  ["blockscalar", { title: "|\n  çok satır\n  başlık" }, ["yaml"]], ["folded", { title: ">\n  katlanmış\n  başlık" }, ["yaml"]],
  ["float", { error: "1.5" }, ["yaml", "schema"]], ["hex", { error: "0x1F" }, ["yaml", "schema"]], ["octal", { error: "0o17" }, ["yaml", "schema"]],
  ["exp", { error: "1e3" }, ["yaml", "schema"]], ["inf", { error: ".inf" }, ["yaml", "schema"]],
]) {
  const w = makeWorld(`yaml-${name}`, { tasks: 3 });
  addRawTask(w, "T20261105-90.md", rawFront(baseLines("T20261105-90", extra)));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"]]) add("S4", w, a, { defer: codes });
  add("S4", w, ["status", "--json", "--no-mark"], { defer: codes });
}
// S5: şemaya uymayan görev → defer schema (TS warnings üretir; ikili [] yazamaz)
for (const [name, lines] of [
  ["extra", baseLines("T20261105-91", { bilinmeyen_alan: "x" })], ["enum", baseLines("T20261105-91", { state: "uçuyor" })], ["idpat", baseLines("T2026115-91")],
  ["opus", baseLines("T20261105-91", { model: "opus" })], ["missing", baseLines("T20261105-91", { title: undefined })], ["datetime", baseLines("T20261105-91", { created: "dün" })],
  ["deps-type", baseLines("T20261105-91", { depends_on: "T20261105-01" })], ["parent-pat", baseLines("T20261105-91", { parent: "X-1" })], ["null-title", baseLines("T20261105-91", { title: "null" })],
  ["num-title", baseLines("T20261105-91", { title: "123" })], ["exp-extra", baseLines("T20261105-91", { experiment: "\n  ponytail: on\n  fazla: x" })],
]) {
  const w = makeWorld(`schema-${name}`, { tasks: 3 });
  addRawTask(w, "T20261105-91.md", rawFront(lines));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"]]) add("S5", w, a, { defer: ["schema", "yaml"] });
  add("S5", w, ["status", "--json", "--no-mark"], { defer: ["schema", "yaml"] });
}
// S5b: frontmatter'sız / boş / bozuk sınırlayıcılı dosya, .md dizin → defer (kod sözleşmede tek değil: dosya hatası sınıfı)
for (const [name, content] of [["nofront", "# başlık\nx\n"], ["empty", ""], ["unterminated", "---\nid: T20261105-92\n"], ["dup-key", rawFront([...baseLines("T20261105-92"), "title: ikinci"])]]) {
  const w = makeWorld(`file-${name}`, { tasks: 2 });
  addRawTask(w, "T20261105-92.md", content);
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"], ["status", "--json", "--no-mark"]]) add("S5", w, a, { defer: ["yaml", "schema", "record", "io"] });
}
{ const w = makeWorld("file-dirmd", { tasks: 2 }); mkdirSync(join(w.home, "kb", "tasks", "T20261105-93.md"));
  add("S5", w, ["task", "list", "--json"], "any"); add("S5", w, ["status", "--json", "--no-mark"], "any"); }
// S6: desteklenmeyen argv → defer argv
{ const w = makeWorld("argv", { tasks: 5, pipelines: 1 });
  for (const a of [["task", "list", "--json", "--full"], ["task", "list", "--json", "--fields", "id,state"], ["task", "list"], ["task", "list", "--help"], ["task", "list", "--json", "x"],
    ["task", "list", "--json", "-h"], ["task", "list", "--json", "--project", ""], ["task", "list", "--json", "--project", "-x"], ["task", "list", "--json", "--bilinmeyen"],
    ["task", "idle"], ["task", "idle", "--json", "--minutes", "01"], ["task", "idle", "--json", "--minutes", "-1"], ["task", "idle", "--json", "--minutes", "x"], ["task", "idle", "--json", "--minutes"],
    ["task", "idle", "--json", "--minutes", "1".repeat(16)], ["task", "list", "--json", "--limit"], ["decision", "list", "--json"], ["kb", "search", "x", "--json"], ["task"], [], ["--json"], ["status", "--json", "--no-mark", "--fazla"],
    ["task", "show", "T20261105-01", "--json"]])
    add("S6", w, a, { defer: ["argv"] });
  // yazma yollu argv: NOP node ile (defer olur, TS çalışmaz → kb'ye yazılmaz); yalnız defer kodu denetlenir
  for (const a of [["status", "--json"], ["status", "--summary", "--json", "--no-mark"], ["status", "--summary", "--hook"], ["status", "--no-mark"], ["status"]]) add("S6", w, a, { defer: ["argv"] }, { nop: true });
}
// S7: çok makine → işçi/belirsiz kimlik forward; beyin native (config katmanı belirsizse config)
{ const cfg = (h) => JSON.stringify({ kbDir: join(h, "kb"), brain: "mac", machines: [
    { name: "mac", os: "darwin", agent: { host: "127.0.0.1", port: 1 }, maxParallel: 1, roots: [h], kbDir: join(h, "kb") },
    { name: "windows", os: "win32", agent: { host: "127.0.0.1", port: 2 }, maxParallel: 1, roots: [h], kbDir: join(h, "kb") }] });
  const w = makeWorld("machines", { tasks: 5, pipelines: 1 }); writeFileSync(join(w.home, "vlad.config.json"), cfg(w.home));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"], ["status", "--json", "--no-mark"]]) {
    add("S7", w, a, { defer: ["forward"] }, { env: { VLAD_MACHINE: "windows" } });
    add("S7", w, a, ["native", "config", "disk", "emulator"], { env: { VLAD_MACHINE: "mac" } });
    add("S7", w, a, { defer: ["forward"] }, { env: { VLAD_MACHINE: "yok-makine" } });
  }
  add("S7", w, ["task", "list", "--json"], { defer: ["forward"] }, { env: { VLAD_MACHINE: "windows", VLAD_FORWARDED: "1" } }); // TS ne derse; kod forward
  const wl = makeWorld("cfg-local", { tasks: 4 }); writeFileSync(join(wl.home, "vlad.config.local.json"), JSON.stringify({ kbDir: join(wl.home, "kb") }));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"]]) add("S7", wl, a, ["native", "config"]);
  const wr = makeWorld("cfg-rel", { tasks: 4 }); writeFileSync(join(wr.home, "vlad.config.json"), JSON.stringify({ kbDir: "kb" }));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"]]) add("S7", wr, a, "native");
  const wk = makeWorld("kbdir-env", { tasks: 4 });
  renameSync(join(wk.home, "kb"), P(`${wk.kind}-kb-elsewhere`));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"]]) add("S7", wk, a, "native", { env: { VLAD_KB_DIR: P(`${wk.kind}-kb-elsewhere`) } });
  const wb = makeWorld("cfg-bad", { tasks: 2 }); writeFileSync(join(wb.home, "vlad.config.json"), "{bozuk");
  for (const a of [["task", "list", "--json"], ["status", "--json", "--no-mark"]]) add("S7", wb, a, { defer: ["config"] });
}
// S10: task idle sırası (eşit idle süreleri kararlı), idle_minutes, last_log; sabit VLAD_TEST_NOW
{ const w = makeWorld("idle-tie", { tasks: 25, tie: true });
  for (const m of ["0", "30", "44", "45", "46", "100000"]) add("S10", w, ["task", "idle", "--minutes", m, "--json"], "native");
  add("S10", w, ["task", "idle", "--json"], "native");
  const w2 = makeWorld("idle-mixed", { tasks: 30, pipelines: 2 });
  for (const m of ["0", "30", "1440"]) add("S10", w2, ["task", "idle", "--json", "--minutes", m], "native");
  // farklı saat dilimleri ve kesirli saniye (sözleşme: (.fff)? kabul, başka biçim time)
  const w3 = makeWorld("idle-time", { tasks: 2 });
  addRawTask(w3, "T20261105-94.md", rawFront(baseLines("T20261105-94", { updated: iso(NOW - 3600_000, "Z").replace("Z", ".123Z") })));
  addRawTask(w3, "T20261105-95.md", rawFront(baseLines("T20261105-95", { updated: iso(NOW - 7200_000, "-05:30") })));
  add("S10", w3, ["task", "idle", "--minutes", "0", "--json"], "native");
  const w4 = makeWorld("idle-time-odd", { tasks: 2 });
  addRawTask(w4, "T20261105-96.md", rawFront(baseLines("T20261105-96", { updated: iso(NOW - 3600_000, "Z").replace("Z", ".123456Z") })));
  add("S10", w4, ["task", "idle", "--minutes", "0", "--json"], ["native", "time"]);
  add("S10", w4, ["task", "list", "--json"], ["native", "time"]);
}
// S13: BOM / CRLF TS gibi (native); geçersiz UTF-8 → utf8
{ const w = makeWorld("bomcrlf", { tasks: 20, pipelines: 2, bom: true, crlf: true, shuffle: true });
  for (const a of [["task", "list", "--json"], ["task", "idle", "--minutes", "0", "--json"], ...w.pipelines.map((p) => ["task", "list", "--json", "--parent", p.id])]) add("S13", w, a, "native");
  add("S13", w, ["status", "--json", "--no-mark"], w.exp.status);
  for (const [name, bytes] of [["badutf8-title", Buffer.concat([Buffer.from(rawFront(baseLines("T20261105-97")).replace("kusurlu", "kus")), Buffer.from([0xff, 0xc3, 0x28])])],
    ["badutf8-front", Buffer.from(rawFront(baseLines("T20261105-97", { title: "AAAA" })).replace("AAAA", "\u0000"), "utf8")]]) {
    const wb = makeWorld(`utf8-${name}`, { tasks: 2 });
    let b = bytes;
    if (name === "badutf8-front") { const i = b.indexOf(0); b = Buffer.concat([b.subarray(0, i), Buffer.from([0xc3, 0x28]), b.subarray(i + 1)]); }
    addRawTask(wb, "T20261105-97.md", b);
    for (const a of [["task", "list", "--json"], ["task", "idle", "--json"], ["status", "--json", "--no-mark"]]) add("S13", wb, a, name === "badutf8-title" ? ["utf8", "native"] : { defer: ["utf8"] });
  }
}
// SYM: symlink görev dosyası / tasks dizini → defer symlink (TS reddeder ya da uyarır)
{ const w = makeWorld("symlink-file", { tasks: 3 });
  const tgt = P("sym-target.md"); writeFileSync(tgt, rawFront(baseLines("T20261105-98")));
  symlinkSync(tgt, join(w.home, "kb", "tasks", "T20261105-98.md"));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"], ["status", "--json", "--no-mark"]]) add("SYM", w, a, { defer: ["symlink"] });
  const wd = makeWorld("symlink-archive", { tasks: 3 });
  const real = P("sym-arch"); mkdirSync(real); writeFileSync(join(real, "T20261105-99.md"), rawFront(baseLines("T20261105-99")));
  symlinkSync(real, join(wd.home, "kb", "tasks", "archive", "2026-09"));
  for (const a of [["task", "list", "--json"], ["task", "idle", "--json"]]) add("SYM", wd, a, { defer: ["symlink"] });
}
// ROLE: rol dosyası yok / model alanı tür dışı → TS davranışı ya da defer role
{ const w = makeWorld("role", { tasks: 3 });
  addRawTask(w, "T20261105-81.md", rawFront(baseLines("T20261105-81", { role: "yok-rol" })));
  writeFileSync(join(w.home, "roles", "tuhaf.md"), "---\nslug: tuhaf\ntitle: T\nkind: executor\nsummary: s\nmodel: 5\n---\n");
  addRawTask(w, "T20261105-82.md", rawFront(baseLines("T20261105-82", { role: "tuhaf" })));
  writeFileSync(join(w.home, "roles", "modelsiz.md"), "---\nslug: modelsiz\ntitle: T\nkind: executor\nsummary: s\n---\n");
  addRawTask(w, "T20261105-83.md", rawFront(baseLines("T20261105-83", { role: "modelsiz", model: "haiku" })));
  for (const a of [["task", "list", "--json"], ["status", "--json", "--no-mark"]]) add("ROLE", w, a, ["native", "role", "disk", "emulator"]);
  add("ROLE", w, ["task", "idle", "--json"], ["native", "role"]);
}
// ST: status alan tablosu — mod (bozuk / imzasız gece penceresi / watch), inbox, bulgular, bayat özet, lint önbelleği yok
{ for (const [name, mode, codes] of [["mode-bad", "{oops", ["native", "mode", "record", "disk", "emulator"]],
    ["mode-night", JSON.stringify({ night: { until: iso(NOW + 3600_000), started: iso(NOW - 3600_000), projects: [], note: null }, watch: false }), { defer: ["mode"] }],
    ["mode-watch", JSON.stringify({ night: null, watch: true }), ["native", "mode", "disk", "emulator"]]]) {
    const w = makeWorld(`st-${name}`, { tasks: 4 }); writeFileSync(join(w.home, "kb", "mode.json"), mode);
    add("ST", w, ["status", "--json", "--no-mark"], codes);
    add("ST", w, ["task", "list", "--json"], "native"); // mod task list'i etkilemez
  }
  const wf = makeWorld("st-finding-bad", { tasks: 3 });
  writeFileSync(join(wf.home, "kb", "findings", "F-beta-009.md"), "---\nid: F-beta-009\nseverity: [yüksek]\n---\n");
  add("ST", wf, ["status", "--json", "--no-mark"], ["native", "record", "schema", "yaml", "disk", "emulator"]);
  add("ST", wf, ["task", "list", "--json"], "native");
  const ws = makeWorld("st-stale", { tasks: 6, pipelines: 1 });
  const card = join(ws.home, "kb", "projects", "alpha.md");
  writeFileSync(card, `${readFileSync(card, "utf8").trimEnd()}\n\n## Durum özeti\n\n_Güncel: ${iso(NOW - 48 * 3600_000)}_\n\nözet\n`);
  add("ST", ws, ["status", "--json", "--no-mark"], ws.exp.status);
  const wi = makeWorld("st-inbox-odd", { tasks: 2 });
  writeFileSync(join(wi.home, "kb", "inbox", "garip-ad.md"), "x"); mkdirSync(join(wi.home, "kb", "inbox", "alt.md"));
  add("ST", wi, ["status", "--json", "--no-mark"], ["native", "record", "io", "disk", "emulator"]);
}
// R: tohumlu rastgele dünyalar × argv (≥2000 vaka); %10 alt küme dışı argv
if (want("R")) {
  const pool = [];
  for (let i = 0; i < 10; i++) pool.push(makeWorld("rand", { shuffle: rnd() < 0.5, crlf: rnd() < 0.3, bom: rnd() < 0.2, tie: rnd() < 0.3 }));
  pool.push(makeWorld("rand-big", { tasks: 120, pipelines: 7, shuffle: true }));
  const fixedN = cases.length;
  while (cases.length - fixedN < COUNT) {
    const w = pick(pool); const r = rnd(); const valid = rnd() >= 0.1;
    const argv = r < 0.55 ? listArgv(w, valid) : r < 0.8 ? idleArgv(valid) : statusArgv(valid);
    let exp = valid ? expFor(w, argv) : { defer: ["argv"] };
    if (valid && argv.some((x, i) => (argv[i - 1] === "--project" && x === "yok") || /^--project=yok$/.test(x))) exp = "any";
    add("R", w, argv, exp);
  }
}

// --- koşu ---
const t0 = Date.now();
const fails = [];
const stats = { cases: 0, native: 0, deferred: 0, byCode: {}, byScenario: {} };
let next = 0;
async function worker() {
  for (;;) {
    const i = next++; if (i >= cases.length) return;
    const c = cases[i];
    const rs = await run("rs", c.argv, c.env, c.nop ? NOP : WRAP);
    const ts = c.nop ? { code: rs.code, out: rs.out } : await run("ts", c.argv, c.env);
    stats.cases++; const sc = (stats.byScenario[c.sc] ??= { cases: 0, fail: 0 }); sc.cases++;
    if (rs.deferred) { stats.deferred++; stats.byCode[rs.trace ?? "?"] = (stats.byCode[rs.trace ?? "?"] ?? 0) + 1; } else stats.native++;
    const errs = judge(c.exp, ts, rs, c.argv);
    if (errs.length) { sc.fail++; fails.push({ sc: c.sc, world: c.w.kind, argv: c.argv, env: Object.fromEntries(Object.entries(c.env).filter(([k]) => !["VLAD_HOME", "VLAD_TEST_NOW"].includes(k))), errs, rsTrace: rs.trace, rsErr: rs.err.slice(0, 300), ...(VERBOSE ? { ts: ts.out.slice(0, 400), rs: rs.out.slice(0, 400) } : {}) }); }
  }
}
await Promise.all(Array.from({ length: JOBS }, worker));

// S12: tarama sırasında görev dosyası yeniden yazılıyor / siliniyor → ikili çökmez (çıkış 0, geçerli JSON, panic yok)
const churnFails = [];
if (want("S12")) {
  const w = makeWorld("churn", { tasks: 40, pipelines: 3 });
  const tdir = join(w.home, "kb", "tasks");
  const victims = readdirSync(tdir).filter((f) => f.endsWith(".md")).slice(0, 10);
  let stop = false, k = 0;
  const churn = async () => {
    while (!stop) {
      const f = victims[k++ % victims.length]; const p = join(tdir, f);
      try {
        const txt = readFileSync(p);
        if (k % 2) { writeFileSync(`${p}.tmp`, txt); renameSync(`${p}.tmp`, p); } else { unlinkSync(p); await new Promise((r) => setTimeout(r, 1)); writeFileSync(p, txt); }
      } catch {}
      await new Promise((r) => setImmediate(r));
    }
  };
  const ch = churn();
  const env = { VLAD_HOME: w.home, VLAD_TEST_NOW: String(NOW) };
  for (let i = 0; i < 40; i++) {
    const argv = pick([["task", "list", "--json"], ["task", "idle", "--minutes", "0", "--json"], ["task", "list", "--json", "--parent", w.pipelines[0].id]]);
    const r = await run("rs", argv, env);
    let okJson = false; try { const j = JSON.parse(Buffer.from(r.out, "latin1").toString("utf8")); okJson = typeof j === "object" && j !== null; } catch {}
    const errs = [];
    if (r.code !== 0) errs.push(`çıkış ${r.code}`);
    if (!okJson) errs.push("stdout geçerli JSON değil");
    if (r.trace === "panic") errs.push("panic");
    if (r.deferred && !["io", "yaml", "schema", "record", "utf8"].includes(r.trace)) errs.push(`beklenmeyen defer kodu ${r.trace}`);
    if (errs.length) churnFails.push({ argv, errs, trace: r.trace });
    stats.byScenario.S12 ??= { cases: 0, fail: 0 }; stats.byScenario.S12.cases++; if (errs.length) stats.byScenario.S12.fail++;
  }
  stop = true; await ch;
}

// S11: gerçek kb (KOPYA) salt okuma — 0 fark, list/idle native, kopyanın mtime/boyut özeti değişmez
const realFails = [];
let realInfo = null;
function treeDigest(dir) {
  const out = [];
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); const st = lstatSync(p); if (st.isDirectory()) walk(p); else out.push(`${p}:${st.mtimeMs}:${st.size}`); } };
  walk(dir); return out.sort().join("\n");
}
let realWorld = null;
if (REAL_KB) {
  const src = realpathSync(REAL_KB);
  const h = P("real-home"); mkdirSync(h);
  cpSync(src, join(h, "kb"), { recursive: true, filter: (p) => !p.split("/").includes(".git") });
  cpSync(join(root, "schemas"), join(h, "schemas"), { recursive: true });
  cpSync(join(root, "roles"), join(h, "roles"), { recursive: true });
  writeFileSync(join(h, "vlad.config.json"), "{}\n");
  realWorld = { home: h, kind: "real-kb" };
  const env = { VLAD_HOME: h, VLAD_TEST_NOW: String(NOW) };
  const before = treeDigest(join(h, "kb"));
  const first = await run("ts", ["task", "list", "--json"], env);
  if (first.code !== 0) throw new Error(`gerçek kb kopyasında TS task list başarısız (${first.code}): ${first.err.slice(0, 300)}`);
  const all = JSON.parse(Buffer.from(first.out, "latin1").toString("utf8"));
  const pipes = all.tasks.filter((t) => t.kind === "pipeline").map((t) => t.id);
  const projs = [...new Set(all.tasks.map((t) => t.project))];
  const argvs = [["task", "list", "--json"], ["task", "list", "--json", "--undigested"], ["task", "list", "--json", "--limit", "10"],
    ["task", "list", "--json", "--state", "running,blocked,stalled,awaiting_approval"], ...STATES.map((st) => ["task", "list", "--json", "--state", st]),
    ...pipes.map((p) => ["task", "list", "--parent", p, "--json"]), ...projs.map((p) => ["task", "list", "--json", "--project", p]),
    ["task", "idle", "--minutes", "30", "--json"], ["task", "idle", "--minutes", "0", "--json"], ["status", "--json", "--no-mark"]];
  for (const argv of argvs) {
    const [rs, ts] = [await run("rs", argv, env), await run("ts", argv, env)];
    const exp = argv[0] === "status" ? ["native", "disk", "emulator", "mode"] : "native";
    const errs = judge(exp, ts, rs, argv);
    if (errs.length) realFails.push({ argv, errs, rsTrace: rs.trace });
  }
  const after = treeDigest(join(h, "kb"));
  if (before !== after) realFails.push({ argv: ["*"], errs: ["kb kopyasının mtime/boyut özeti değişti (okuma yolu yazdı)"] });
  realInfo = { source: src, tasks: all.tasks.length, pipelines: pipes.length, argv: argvs.length, fail: realFails.length };
}

// --- süre/bellek ölçümü (S14): sıralı, spawn maliyeti dahil ---
let benchOut = null;
const benchFails = [];
if (BENCH > 0) {
  const w = realWorld ?? makeWorld("bench", { tasks: 400, pipelines: 7 });
  const env = { PATH: SAFE_PATH, HOME: FAKE_HOME, VLAD_HOME: w.home, VLAD_TEST_NOW: String(NOW), VLAD_READ_NODE: process.execPath };
  const anyPipe = JSON.parse(spawnSync(process.execPath, [TS, "task", "list", "--json"], { env, encoding: "utf8" }).stdout).tasks.find((t) => t.kind === "pipeline")?.id;
  const scen = { "task list --parent": ["task", "list", "--parent", anyPipe ?? "T20990101-01", "--json"], "task idle": ["task", "idle", "--minutes", "30", "--json"] };
  const time = (cmd, args) => {
    for (let i = 0; i < 3; i++) spawnSync(cmd, args, { env, stdio: "ignore" });
    const xs = [];
    for (let i = 0; i < BENCH; i++) { const t = process.hrtime.bigint(); spawnSync(cmd, args, { env, stdio: "ignore" }); xs.push(Number(process.hrtime.bigint() - t) / 1e6); }
    xs.sort((a, b) => a - b); return { med: +xs[Math.floor(xs.length / 2)].toFixed(1), min: +xs[0].toFixed(1), max: +xs[xs.length - 1].toFixed(1) };
  };
  const rss = (cmd, args) => {
    const flag = process.platform === "darwin" ? "-l" : "-v";
    const r = spawnSync("/usr/bin/time", [flag, cmd, ...args], { env, encoding: "utf8" });
    const m = process.platform === "darwin" ? /(\d+)\s+maximum resident set size/.exec(r.stderr) : /Maximum resident set size \(kbytes\): (\d+)/.exec(r.stderr);
    return m ? +(Number(m[1]) / (process.platform === "darwin" ? 1048576 : 1024)).toFixed(1) : null;
  };
  benchOut = { runs: BENCH, world: w.kind, load: (await import("node:os")).loadavg().map((x) => +x.toFixed(2)), ms: {}, rssMB: {} };
  for (const [name, a] of Object.entries(scen)) {
    benchOut.ms[name] = { rust: time(RS, a), ts: time(process.execPath, [TS, ...a]) };
    benchOut.rssMB[name] = { rust: rss(RS, a), ts: rss(process.execPath, [TS, ...a]) };
    // S14 eşikleri (spec): medyan ≤40 ms, max RSS ≤20 MB — duvar saati eşiği: yalnız --bench-assert ile ve düşük yükte anlamlı
    if (BENCH_ASSERT) {
      if (benchOut.ms[name].rust.med > 40) benchFails.push(`${name}: medyan ${benchOut.ms[name].rust.med} ms > 40`);
      if (benchOut.rssMB[name].rust == null || benchOut.rssMB[name].rust > 20) benchFails.push(`${name}: max RSS ${benchOut.rssMB[name].rust} MB > 20`);
    }
  }
}

const seconds = +((Date.now() - t0) / 1000).toFixed(1);
const total = fails.length + churnFails.length + realFails.length + benchFails.length;
console.log(JSON.stringify({ seed: SEED, nodeOnSafePath, cases: stats.cases, native: stats.native, deferred: stats.deferred, byCode: stats.byCode, byScenario: stats.byScenario,
  failures: fails.length, churnFailures: churnFails.length, realKb: realInfo, realFailures: realFails.length, bench: benchOut, benchFailures: benchFails, seconds }));
for (const f of [...fails.slice(0, VERBOSE ? fails.length : 25), ...churnFails.slice(0, 10), ...realFails.slice(0, VERBOSE ? realFails.length : 25)]) console.log(JSON.stringify(f));
for (const b of benchFails) console.log(JSON.stringify({ bench: b }));
process.exit(total ? 1 : 0);
