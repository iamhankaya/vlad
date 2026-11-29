// T20261128-23 vlad-read doğrulama fazı (çatı T20261128-18, D-vlad-094): hata avı vakaları, TS ↔ Rust bayt eşliği.
// Kabul koşucusunun (scripts/vlad-read-diff.mjs) üretmediği kenarlar: kırık karar dosyalı proje (F-vlad-420), symlink + `..` içeren
// VLAD_HOME / config kbDir (F-vlad-421), Durum özeti damga biçimleri, büyük --minutes/--limit, VLAD_TEST_NOW biçimleri, TZ.
//
// `it.fails` = hatayı kanıtlayan test (repo deseni, test/acceptance/monitor-verify.test.ts): üretim kodu düzelince "beklenmedik
// geçti" diye kırılır, o zaman `it.fails` → `it` yapılır. Gate'te ikili yoksa (temiz worktree) blok atlanır; önce
// `node scripts/build-native.mjs vlad-read`.
// Gerçek kaynak koruması: her dünya realpath'i doğrulanmış mkdtemp kökünde; HOME oraya çevrilir; yalnız o kök silinir.
import { chmodSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { spawnGuarded as spawnSync } from "../support/spawn-vlad.js"; // F-vlad-258: timeout + maxBuffer korumalı

const root = join(import.meta.dirname, "..", "..");
const CLI = join(root, "dist", "cli.js");
const BIN = join(root, "dist", "bin", "vlad-read");
const SAFE_PATH = "/usr/bin:/bin:/usr/sbin:/sbin";
const NOW = Math.floor(Date.now() / 60_000) * 60_000; // göreli saat (sabit takvim tarihi yok)
const isoAgo = (h: number): string => new Date(NOW - h * 3_600_000).toISOString().replace(/\.\d+Z$/, "Z");

const tmpReal = realpathSync(tmpdir());
const roots: string[] = [];
afterAll(() => {
  for (const d of roots) {
    const r = realpathSync(d);
    if (!r.startsWith(tmpReal + "/")) continue;
    spawnSync("/bin/chmod", ["-R", "u+rwx", r]); // 000 yapılan fixture dosyaları silinebilsin
    rmSync(r, { recursive: true, force: true });
  }
});
function newRoot(): string {
  const d = realpathSync(mkdtempSync(join(tmpdir(), "vlad-read-verify-")));
  if (!d.startsWith(tmpReal + "/")) throw new Error(`geçici dizin dışı: ${d}`);
  roots.push(d);
  return d;
}
/** kb-mini tabanlı VLAD_HOME (kod kökü dosyaları: schemas, roles). */
function home(dir: string, mut?: (h: string) => void): string {
  mkdirSync(dir, { recursive: true });
  cpSync(join(root, "test", "fixtures", "kb-mini", "kb"), join(dir, "kb"), { recursive: true });
  cpSync(join(root, "schemas"), join(dir, "schemas"), { recursive: true });
  cpSync(join(root, "roles"), join(dir, "roles"), { recursive: true });
  writeFileSync(join(dir, "vlad.config.json"), "{}\n");
  mkdirSync(join(dir, "home"), { recursive: true });
  mut?.(dir);
  return dir;
}
const task = (id: string, o: { updated?: string } = {}): string =>
  `---\nid: ${id}\nproject: alpha\ntitle: t\nkind: dev\nstate: running\nautonomy: commit\nbranch: null\nworktree: null\nsession_id: null\n` +
  `created: ${o.updated ?? "2026-11-05T21:34:49+03:00"}\nupdated: ${o.updated ?? "2026-11-05T21:35:04+03:00"}\nerror: null\nrole: null\nparent: null\ndepends_on: []\nphase: null\n---\n\n## Tanım\nx\n\n## İlerleme\n`;
const card = (h: string, slug: string, summary: string | null): void =>
  writeFileSync(join(h, "kb", "projects", `${slug}.md`),
    `---\nslug: ${slug}\nname: ${slug}\npath: /nonexistent/${slug}\nstack:\n  - ts\nstatus: active\nautonomy: commit\nlast_activity: null\nlast_scanned: null\n---\n\n## Özet\nx\n` +
    (summary === null ? "" : `\n## Durum özeti\n${summary}\n`));

type Run = { status: number | null; stdout: string; stderr: string };
function both(argv: string[], env: Record<string, string>): { ts: Run; rs: Run; deferred: boolean } {
  const e = { PATH: SAFE_PATH, VLAD_TEST_NOW: String(NOW), ...env };
  const ts = spawnSync(process.execPath, [CLI, ...argv], { env: e, encoding: "utf8", timeout: 60_000 });
  const rs = spawnSync(BIN, argv, { env: { ...e, VLAD_READ_NODE: process.execPath, VLAD_READ_TRACE: "1" }, encoding: "utf8", timeout: 60_000 });
  return { ts, rs, deferred: /^vlad-read defer: /m.test(rs.stderr) };
}
/** TS ile bayt bayt aynı stdout + çıkış kodu (FARK denetimi). */
function expectParity(argv: string[], env: Record<string, string>, label = ""): { deferred: boolean } {
  const { ts, rs, deferred } = both(argv, env);
  expect(rs.status, `${label} çıkış kodu (rs trace: ${rs.stderr.trim().slice(0, 200)})`).toBe(ts.status);
  expect(rs.stdout, `${label} stdout`).toBe(ts.stdout);
  return { deferred };
}
/**
 * Hata kanıtı (`it.fails`), ama yalnız DOĞRU nedenle: gövde yalnız eşlik iddiasında (`<etiket> stdout|çıkış kodu`) patlarsa
 * "beklenen kırmızı" sayılır. Başka nedenle patlarsa (ön koşul, ortam) hata yutulur → it.fails "beklenmedik geçti" der → test kırmızı.
 */
function bug(name: string, fn: () => void): void {
  it.fails(name, () => {
    try { fn(); } catch (e) {
      const msg = (e as Error).message;
      if (/^F-vlad-42[01][^:]* (stdout|çıkış kodu)/.test(msg)) throw e;
      console.error(`yanlış nedenle kırmızı (${name}): ${msg}`);
    }
  });
}
const STATUS = ["status", "--json", "--no-mark"];
const ALL = [["task", "list", "--json"], ["task", "idle", "--json", "--minutes", "0"], STATUS];

describe.skipIf(process.platform === "win32" || !existsSync(CLI) || !existsSync(BIN))("vlad-read doğrulama (dist/bin/vlad-read)", { timeout: 300_000 }, () => {
  // F-vlad-420: projectStatusRead TS'te kartın Durum özeti ne olursa olsun listDecisions({project}) okur; karar dosyası okunamazsa
  // atar ve staleSummaries projeyi ATLAR. Rust damgasız/özetsiz kartta karar dosyasına bakmadan "bayat"/"yok" yazıyor (defer yok).
  for (const kind of ["dizin", "000"] as const) {
    for (const [label, summary] of [["damgasız", "metin"], ["yok", null]] as const) {
      bug(`F-vlad-420: karar dosyası okunamıyor (${kind}), özet ${label} → staleSummaries TS gibi projeyi atlar (ya da defer)`, () => {
        const h = home(join(newRoot(), "h"), (h) => {
          card(h, "alpha", summary);
          const dec = join(h, "kb", "decisions", "alpha.md");
          if (kind === "dizin") { rmSync(dec); mkdirSync(dec); } else chmodSync(dec, 0o000);
        });
        const { ts } = both(STATUS, { VLAD_HOME: h, HOME: join(h, "home") });
        expect(JSON.parse(ts.stdout).staleSummaries.map((s: { slug: string }) => s.slug), "TS ön koşulu: alpha atlanır").not.toContain("alpha");
        expectParity(STATUS, { VLAD_HOME: h, HOME: join(h, "home") }, "F-vlad-420");
      });
    }
  }
  // it.fails ön koşul hatasını da yutar: ön koşullar ayrıca yeşil testte sınanır (kırmızının nedeni yalnız eşlik farkı olsun)
  it("F-vlad-420/421 ön koşulları (TS davranışı): kırık karar dosyalı proje atlanır; <link>/../H sözcüksel çözülür", () => {
    const h = home(join(newRoot(), "h"), (h) => { card(h, "alpha", "metin"); chmodSync(join(h, "kb", "decisions", "alpha.md"), 0o000); });
    const t1 = both(STATUS, { VLAD_HOME: h, HOME: join(h, "home") }).ts;
    expect(t1.status).toBe(0);
    expect(JSON.parse(t1.stdout).staleSummaries.map((s: { slug: string }) => s.slug)).not.toContain("alpha");
    const { tricky, base } = symlinkWorld();
    const t2 = both(["task", "list", "--json"], { VLAD_HOME: tricky, HOME: base }).ts;
    expect(t2.status).toBe(0);
    expect(t2.stdout).toContain("T20261201-01");
    expect(t2.stdout).not.toContain("T20261201-02");
  });
  it("F-vlad-420 sınırı: damgalı özetli kartta okunamayan karar dosyası zaten eşit", () => {
    const h = home(join(newRoot(), "h"), (h) => { card(h, "alpha", `_Güncel: ${isoAgo(1)}_\nx`); chmodSync(join(h, "kb", "decisions", "alpha.md"), 0o000); });
    expectParity(STATUS, { VLAD_HOME: h, HOME: join(h, "home") });
  });

  // F-vlad-421: TS path.resolve `..`'yu SÖZCÜKSEL çözer (link/../H = <link'in bulunduğu dizin>/H); Rust fiziksel çözüyor
  // (link hedefinin üstü). İki hedef de varsa ikili sessizce BAŞKA kb'yi okur (defer yok). VLAD_KB_DIR yolu doğru (aşağıda yeşil).
  function symlinkWorld(): { lexical: string; tricky: string; base: string } {
    const base = newRoot();
    home(join(base, "lex", "d", "H"), (h) => writeFileSync(join(h, "kb", "tasks", "T20261201-01.md"), task("T20261201-01"))); // sözcüksel hedef
    home(join(base, "phys", "H"), (h) => writeFileSync(join(h, "kb", "tasks", "T20261201-02.md"), task("T20261201-02"))); // fiziksel hedef
    mkdirSync(join(base, "phys", "x"), { recursive: true });
    symlinkSync(join(base, "phys", "x"), join(base, "lex", "d", "link"));
    return { lexical: join(base, "lex", "d", "H"), tricky: `${join(base, "lex", "d", "link")}/../H`, base };
  }
  for (const argv of ALL) {
    bug(`F-vlad-421: VLAD_HOME=<link>/../H → TS ile aynı (sözcüksel) kb: ${argv.join(" ")}`, () => {
      const { tricky, base } = symlinkWorld();
      const { ts } = both(argv, { VLAD_HOME: tricky, HOME: base });
      expect(ts.stdout, "TS ön koşulu: sözcüksel hedef okunur").toContain("T20261201-01");
      expectParity(argv, { VLAD_HOME: tricky, HOME: base }, "F-vlad-421 VLAD_HOME");
    });
    bug(`F-vlad-421: config kbDir=<link>/../H/kb → TS ile aynı (sözcüksel) kb: ${argv.join(" ")}`, () => {
      const { tricky, base } = symlinkWorld();
      const c = home(join(base, "cfg"));
      writeFileSync(join(c, "vlad.config.json"), JSON.stringify({ kbDir: `${tricky}/kb` }));
      const { ts } = both(argv, { VLAD_HOME: c, HOME: base });
      expect(ts.stdout, "TS ön koşulu: sözcüksel hedef okunur").toContain("T20261201-01");
      expectParity(argv, { VLAD_HOME: c, HOME: base }, "F-vlad-421 config kbDir");
    });
    it(`F-vlad-421 sınırı: VLAD_KB_DIR=<link>/../H/kb zaten eşit: ${argv.join(" ")}`, () => {
      const { tricky, lexical, base } = symlinkWorld();
      expectParity(argv, { VLAD_HOME: lexical, VLAD_KB_DIR: `${tricky}/kb`, HOME: base });
    });
  }

  // Durum özeti damgası JS Date.parse ile okunur (esnek); Rust ya aynı sonucu vermeli ya da defer etmeli.
  it("Durum özeti damga biçimleri (Date.parse esnekliği, 24 sa sınırı, > 5 yeni kayıt eşiği): TS ile aynı", () => {
    const stamps = [isoAgo(1), isoAgo(30), isoAgo(24), isoAgo(23.99), "2026-11-28", "2026-11-28T10:00", "2026-11-28 10:00:00", "Nov 28 2026", "28 Kasım 2026",
      "2026-11-28T10:00:00+0300", "+002026-11-28T10:00:00Z", "2026-02-30T00:00:00Z", "2026-11-28T25:00:00Z", "  2026-11-28T10:00:00Z", "2026-11-28T10:00:00z",
      "1", "2026", "2026-11", "Sat, 28 Nov 2026 10:00:00 GMT", "2026-11-28T10:00:00.1234Z", "x"];
    const base = newRoot();
    stamps.forEach((st, i) => {
      const h = home(join(base, `s${i}`), (h) => {
        card(h, "alpha", `_Güncel: ${st}_\n\nmetin`);
        for (let j = 1; j <= 7; j++) writeFileSync(join(h, "kb", "tasks", `T20261120-0${j}.md`), task(`T20261120-0${j}`, { updated: isoAgo(j * 0.5) }));
      });
      expectParity(STATUS, { VLAD_HOME: h, HOME: join(h, "home") }, `damga ${JSON.stringify(st)}`);
    });
  });

  it("büyük --minutes (minutes*60000 > 2^53) ve --limit (2^31, 2^32, 15 hane): TS ile aynı", () => {
    const h = home(join(newRoot(), "h"));
    const env = { VLAD_HOME: h, HOME: join(h, "home") };
    for (const m of ["999999999999999", "150119987579", "150119987580", "9007199254741", "100000000000000"]) expectParity(["task", "idle", "--json", "--minutes", m], env, `minutes ${m}`);
    for (const l of ["999999999999999", "4294967296", "2147483648"]) expectParity(["task", "list", "--json", "--limit", l], env, `limit ${l}`);
  });

  it("VLAD_TEST_NOW biçimleri (baştaki sıfır, 0, sınır dışı, boş, boşluklu, üslü) ve TZ: TS ile aynı", () => {
    const h = home(join(newRoot(), "h"));
    for (const n of ["0", "000000000000001", String(NOW).padStart(15, "0"), "999999999999999", "8640000000000000", ` ${NOW}`, "", "abc", "1e12"])
      for (const a of ALL) expectParity(a, { VLAD_HOME: h, HOME: join(h, "home"), VLAD_TEST_NOW: n }, `NOW=${JSON.stringify(n)}`);
    for (const tz of ["UTC", "Asia/Kolkata", "Pacific/Chatham", "Etc/GMT+12", "bozuk/TZ"])
      for (const a of ALL) expectParity(a, { VLAD_HOME: h, HOME: join(h, "home"), TZ: tz }, `TZ=${tz}`);
  });

  it("karar tarihi ile özet günü karşılaştırması (sonra / aynı gün / önce, geçerli+geçersiz karışık): TS ile aynı", () => {
    const base = newRoot();
    for (const [k, d] of [["sonra", "2099-01-01"], ["aynı gün", "AS"], ["önce", "2000-01-01"]] as const) {
      const as = isoAgo(30);
      const h = home(join(base, k), (h) => {
        card(h, "alpha", `_Güncel: ${as}_\nx`);
        let txt = "# Karar Günlüğü — alpha\n";
        for (let i = 1; i <= 7; i++) txt += `\n### ${d === "AS" ? as.slice(0, 10) : d} — alpha — K${i}\n- **ID:** D-alpha-00${i}\n- **Durum:** ${i % 2 ? "geçerli" : "geçersiz"}\ngövde\n`;
        writeFileSync(join(h, "kb", "decisions", "alpha.md"), txt);
      });
      expectParity(STATUS, { VLAD_HOME: h, HOME: join(h, "home") }, `karar ${k}`);
    }
  });

  it("okuma yolu yazmaz: doğrulama dünyalarında ikili koşusu kb dosyalarının içeriğini değiştirmez", () => {
    const h = home(join(newRoot(), "h"), (h) => card(h, "alpha", "metin"));
    const snap = (): string => ["tasks/T20261105-01.md", "projects/alpha.md", "decisions/alpha.md"].map((f) => readFileSync(join(h, "kb", f), "utf8")).join("\0");
    const before = snap();
    for (const a of ALL) both(a, { VLAD_HOME: h, HOME: join(h, "home") });
    expect(snap()).toBe(before);
  });
});
