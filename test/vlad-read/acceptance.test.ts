// T20261128-21 vlad-read kabul testleri (D-vlad-094; spec T20261128-19 S1–S15, sözleşme T20261128-20 contract.json).
// Koşucu: scripts/vlad-read-diff.mjs (FARK: TS ↔ Rust stdout + çıkış kodu bayt bayt; BEKLENTİ: native / defer kodu).
//
// İki bölüm:
//   1. Harness öz-sınaması (bugün YEŞİL, ikili gerekmez): sahte ikililerle koşucunun gerçekten yakaladığını gösterir — her şeyi
//      defer eden iskelet BEKLENTİ'ye, yanlış çıktı FARK'a, PATH'teki node'a gizlice giden ikili FARK'a takılır. Kabul kırmızısı
//      harness hatasından değil eksik uygulamadan gelmeli.
//   2. Kabul (dist/bin/vlad-read derliyse; `node scripts/build-native.mjs vlad-read`): senaryo başına 0 hata. Uygulama (T20261128-22)
//      gelene dek KIRMIZI başlar: iskelet her yolda `not_implemented` ile defer eder (yalnız S6 argv yeşil).
// Gerçek kaynak koruması: koşucu yalnız mkdtemp altında çalışır, HOME'u oraya çevirir; burada da yalnız mkdtemp kullanılır.
import { chmodSync, existsSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { runSpawn } from "../support/spawn-vlad.js";

const root = join(import.meta.dirname, "..", "..");
const SCRIPT = join(root, "scripts", "vlad-read-diff.mjs");
const CLI = join(root, "dist", "cli.js");
const BIN = join(root, "dist", "bin", process.platform === "win32" ? "vlad-read.exe" : "vlad-read");

type Summary = { cases: number; native: number; deferred: number; byCode: Record<string, number>; byScenario: Record<string, { cases: number; fail: number }>; failures: number; churnFailures: number };
type Fail = { sc: string; argv: string[]; errs: string[] };
function diff(args: string[], env: Record<string, string> = {}): { status: number | null; summary: Summary; fails: Fail[]; raw: string } {
  const r = runSpawn(process.execPath, [SCRIPT, ...args], { env, timeoutMs: 280_000, maxBuffer: 64 * 1024 * 1024 });
  const lines = r.stdout.trim().split("\n").filter(Boolean);
  expect(lines.length, `koşucu çıktısı yok: ${r.stderr}`).toBeGreaterThan(0);
  return { status: r.status, summary: JSON.parse(lines[0]), fails: lines.slice(1).map((l) => JSON.parse(l)).filter((f) => f.errs), raw: r.stdout + r.stderr };
}
const show = (fails: Fail[]) => fails.slice(0, 8).map((f) => `${f.sc} ${f.argv.join(" ")}: ${f.errs.join("; ")}`).join("\n");

const tmp: string[] = [];
afterAll(() => { for (const d of tmp) if (realpathSync(d).startsWith(realpathSync(tmpdir()))) rmSync(d, { recursive: true, force: true }); });
function fakeBin(name: string, body: string): string {
  const d = mkdtempSync(join(tmpdir(), "vlad-read-fake-"));
  tmp.push(d);
  const p = join(d, name);
  writeFileSync(p, `#!/bin/sh\n${body}\n`);
  chmodSync(p, 0o755);
  return p;
}

describe.skipIf(process.platform === "win32" || !existsSync(CLI))("vlad-read-diff harness öz-sınaması (sahte ikililer)", { timeout: 300_000 }, () => {
  it("iskelet gibi her yolda sözleşmeye uygun defer eden ikili: FARK 0, ama native beklenen her vaka BEKLENTİ hatası", () => {
    const bin = fakeBin("defer-all", `echo "vlad-read defer: not_implemented: sahte" >&2\nexec "$VLAD_READ_NODE" ${JSON.stringify(CLI)} "$@"`);
    const { status, summary, fails } = diff(["--only", "S1,S2,S6", "--count", "0"], { VLAD_READ_BIN: bin });
    expect(status).toBe(1);
    expect(fails.flatMap((f) => f.errs).filter((e) => !e.startsWith("beklenti")), "yalnız BEKLENTİ hatası olmalı (FARK yok)").toEqual([]);
    // S1'in native bekleyen her vakası (olmayan çatı "any" hariç) BEKLENTİ'ye takılır
    expect(fails.filter((f) => f.sc === "S1").every((f) => f.errs.some((e) => e.startsWith('beklenti "native"')))).toBe(true);
    expect(summary.byScenario.S1.fail).toBeGreaterThan(0);
    expect(summary.native).toBe(0);
    expect(summary.byCode.not_implemented).toBe(summary.cases);
  });

  it("trace satırı yazmadan defer eden ikili: protokol hatası (defer tespiti trace'e güvenmez, sarmalayıcıdan gelir)", () => {
    const bin = fakeBin("defer-silent", `exec "$VLAD_READ_NODE" ${JSON.stringify(CLI)} "$@"`);
    const { status, fails } = diff(["--only", "S1", "--count", "0"], { VLAD_READ_BIN: bin });
    expect(status).toBe(1);
    expect(fails.every((f) => f.errs.some((e) => e.startsWith("trace:"))), show(fails)).toBe(true);
  });

  it("sarmalayıcıyı atlayıp PATH'teki node'a giden ikili native sayılmaz: dar PATH'te çalışamaz → FARK", () => {
    const bin = fakeBin("sneaky", `exec node ${JSON.stringify(CLI)} "$@"`);
    const { status, summary, fails } = diff(["--only", "S1", "--count", "0"], { VLAD_READ_BIN: bin });
    expect(status).toBe(1);
    expect(summary.native, "sarmalayıcı çağrılmadı → native sınıfı").toBe(summary.cases);
    expect(fails.every((f) => f.errs.some((e) => /^çıkış |^stdout farklı/.test(e))), show(fails)).toBe(true);
  });

  it("yanlış JSON basan ikili: her vakada stdout FARK'ı", () => {
    const bin = fakeBin("liar", `printf '{"tasks":[],"warnings":[]}\\n'`);
    const { status, summary, fails } = diff(["--only", "S1,S10", "--count", "0"], { VLAD_READ_BIN: bin });
    expect(status).toBe(1);
    // TS çıktısı tesadüfen boş listeye eşit olan vaka (olmayan çatı) dışında hepsi yakalanır
    expect(summary.failures).toBeGreaterThan(summary.cases / 2);
    expect(fails.every((f) => f.errs.includes("stdout farklı")), show(fails)).toBe(true);
  });

  it("TS'in kendisi deterministik: aynı vakada TS'i iki kez koşan ikili (doğru defer + trace) yalnız BEKLENTİ'ye takılır, rastgele vakalarda FARK 0", () => {
    const bin = fakeBin("defer-ok", `echo "vlad-read defer: argv" >&2\nexec "$VLAD_READ_NODE" ${JSON.stringify(CLI)} "$@"`);
    const { summary, fails } = diff(["--only", "R,S6", "--count", "150", "--seed", "11"], { VLAD_READ_BIN: bin });
    expect(summary.cases).toBeGreaterThanOrEqual(150);
    expect(fails.flatMap((f) => f.errs).filter((e) => !e.startsWith("beklenti")), show(fails)).toEqual([]);
    expect(summary.byScenario.S6.fail, "S6 yalnız argv defer bekler").toBe(0);
  });
});

// Kabul: gerçek ikiliyle. Senaryo adları spec T20261128-19 "### Senaryolar" (S8, S9 ve S15'in eklenti kısmı claude-mods görevinde).
const SCENARIOS: [string, string][] = [
  ["S1", "pipeline fazları: task list --parent <id> --json native ve TS ile aynı"],
  ["S2", "filtreler (--state/--project/--undigested/--limit, = biçimi, yinelenen bayrak) native; geçersiz --limit argv defer"],
  ["S3", "2. katman YAML (\\\\ kaçışlı çift tırnak, experiment iç içe map, released_ops map listesi, last_green_gate, ~/boş null, blok liste) native"],
  ["S4", "anchor/alias/tag/flow map/flow liste/block scalar/float/hex/oktal → defer yaml (şemaya takılan sayılar: schema)"],
  ["S5", "şemaya uymayan / frontmatter'sız / bozuk görev dosyası → defer (TS warnings dolu; ikili [] yazamaz)"],
  ["S6", "alt küme dışı argv (--full, --fields, --json'suz, --help, konumsal, kısa bayrak, boş/tireli değer, yazma yollu status) → defer argv"],
  ["S7", "çok makine: işçi ve belirsiz kimlik forward, bozuk config config; beyin, göreli kbDir, VLAD_KB_DIR native"],
  ["S10", "task idle: sabit VLAD_TEST_NOW, eşit idle süreleri kararlı sıra, idle_minutes, last_log, saat dilimleri native"],
  ["S12", "tarama sırasında dosya yeniden yazılıyor/siliniyor: ikili çökmez (çıkış 0, geçerli JSON, panic yok; defer yalnız io/yaml/schema/record/utf8)"],
  ["S13", "BOM + CRLF + karışık alan sırası native; frontmatter'da geçersiz UTF-8 → defer utf8"],
  ["SYM", "symlink görev dosyası / arşiv dizini → defer symlink"],
  ["ROLE", "rol dosyası yok / model tür dışı / modelsiz rol: TS ile aynı (native ya da defer role)"],
  ["ST", "status --json --no-mark alan tablosu: mod (bozuk / imzasız gece penceresi / watch), bulgu, bayat özet, inbox; ortam: disk/emulator"],
];
describe.skipIf(process.platform === "win32" || !existsSync(CLI) || !existsSync(BIN))("vlad-read kabul (dist/bin/vlad-read)", { timeout: 300_000 }, () => {
  for (const [sc, what] of SCENARIOS) {
    it(`${sc}: ${what}`, () => {
      const { summary, fails } = diff(["--only", sc, "--count", "0"]);
      const s = summary.byScenario[sc];
      expect(s?.cases, `${sc} vakası üretilmedi`).toBeGreaterThan(0);
      expect(s.fail, show(fails)).toBe(0);
    });
  }

  it("R: tohumlu rastgele dünyalar × argv (seed 7, 400 vaka; tam koşu test:native'de ≥2000): FARK ve BEKLENTİ 0", () => {
    const { status, summary, fails } = diff(["--only", "R", "--count", "400", "--seed", "7"]);
    expect(summary.byScenario.R.cases).toBeGreaterThanOrEqual(400);
    expect(summary.native, "desteklenen alt kümede ikili cevap vermeli (hepsi defer değil)").toBeGreaterThan(0);
    expect(summary.byScenario.R.fail, show(fails)).toBe(0);
    expect(status).toBe(0);
  });
});
