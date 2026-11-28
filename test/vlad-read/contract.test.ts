// T20261128-20 vlad-read sözleşmesi (D-vlad-094): TS CLI'nin ikilinin taklit edeceği çıktı şekli, Rust iskeletinin
// sabitleri ve derleme kaydı `native/vlad-read/contract.json`'a karşı sabitlenir. Şekil (anahtar/alan sırası, saat dikişi,
// --no-mark'ın yazmaması) burada; bayt bayt TS ↔ Rust eşliği kabul fazının işi (scripts/vlad-read-diff.mjs, T20261128-21).
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterAll, describe, expect, it } from "vitest";
import { SHORT_FIELDS } from "../../src/cli/groups/task-list.js";
import { runSpawn, spawnVlad } from "../support/spawn-vlad.js";

const root = join(import.meta.dirname, "..", "..");
const contract = JSON.parse(readFileSync(join(root, "native", "vlad-read", "contract.json"), "utf8"));
const O = contract.output;

const homes: string[] = [];
afterAll(() => { for (const h of homes) rmSync(h, { recursive: true, force: true }); });

/** kb-mini kopyası + şema/roller; config yok (kbDir = <home>/kb, machines yok). */
function miniHome(): string {
  const h = mkdtempSync(join(tmpdir(), "vlad-read-contract-"));
  homes.push(h);
  cpSync(join(root, "test", "fixtures", "kb-mini", "kb"), join(h, "kb"), { recursive: true });
  for (const d of ["logs", "inbox/processed", "journal"]) mkdirSync(join(h, "kb", d), { recursive: true });
  cpSync(join(root, "schemas"), join(h, "schemas"), { recursive: true });
  cpSync(join(root, "roles"), join(h, "roles"), { recursive: true });
  writeFileSync(join(h, "vlad.config.json"), "{}\n");
  return h;
}
const cli = (h: string, args: string[], env: Record<string, string> = {}) => spawnVlad({ args, env: { VLAD_HOME: h, ...env } });
const json = (h: string, args: string[], env: Record<string, string> = {}) => {
  const r = cli(h, args, env);
  expect(r.status, `${args.join(" ")}: ${r.stderr}`).toBe(0);
  return JSON.parse(r.stdout);
};
/** `keys` (yalnız var olanlar) `order`'ın sırayı koruyan alt dizisi mi; `?` ile bitmeyen her anahtar zorunlu. */
function expectOrdered(keys: string[], order: string[], what: string): void {
  const names = order.map((k) => k.replace(/\?$/, ""));
  expect(keys.filter((k) => !names.includes(k)), `${what}: sözleşme dışı anahtar`).toEqual([]);
  expect(keys, `${what}: sıra`).toEqual(names.filter((k) => keys.includes(k)));
  for (const k of order) if (!k.endsWith("?")) expect(keys, `${what}: zorunlu ${k}`).toContain(k);
}
/** kb ağacının (yol → mtime/boyut) özeti: --no-mark yolunun hiçbir şey yazmadığını gösterir. */
function treeDigest(dir: string): string {
  const out: string[] = [];
  const walk = (d: string) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) walk(p);
      else { const s = statSync(p); out.push(`${p}:${s.mtimeMs}:${s.size}`); }
    }
  };
  walk(dir);
  return out.sort().join("\n");
}

describe("vlad-read sözleşmesi: kayıtlar", () => {
  it("contract.json taskListFields == TS SHORT_FIELDS (aynı sıra)", () => {
    expect(O.taskListFields).toEqual(SHORT_FIELDS);
  });

  it("Rust Defer::CODES kümesi == contract.json defer.codes", () => {
    const src = readFileSync(join(root, "native", "vlad-read", "src", "defer.rs"), "utf8");
    const m = /pub const CODES: \[&'static str; (\d+)\] = \[([\s\S]*?)\];/.exec(src);
    expect(m, "defer.rs CODES dizisi bulunamadı").not.toBeNull();
    const codes = [...m![2].matchAll(/"([a-z0-9_]+)"/g)].map((x) => x[1]);
    expect(codes.length).toBe(Number(m![1]));
    expect([...codes].sort()).toEqual([...contract.defer.codes].sort());
  });

  it("build-native.mjs vlad-read crate'ini dist/bin'e derler; Cargo.toml nix/serde içermez (Windows'ta derlenir)", () => {
    const script = readFileSync(join(root, "scripts", "build-native.mjs"), "utf8");
    expect(script).toMatch(/"vlad-read":\s*\{\s*dir:\s*join\(root,\s*"native",\s*"vlad-read"\),\s*out:\s*join\(root,\s*"dist",\s*"bin"\)\s*\}/);
    const toml = readFileSync(join(root, "native", "vlad-read", "Cargo.toml"), "utf8");
    const deps = /\[dependencies\]([\s\S]*?)(?:\n\[|$)/.exec(toml)![1].split("\n").filter((l) => /^\s*[a-z]/.test(l)).map((l) => l.split("=")[0].trim());
    for (const d of deps) expect(["regex", "libc"], `izin verilmeyen bağımlılık: ${d}`).toContain(d);
    expect(toml).not.toMatch(/^panic\s*=\s*"abort"/m); // catch_unwind → defer
    const pkg = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
    expect(pkg.scripts["test:native"]).toContain("--manifest-path native/vlad-read/Cargo.toml");
  });
});

describe("vlad-read sözleşmesi: TS çıktı şekli (kb-mini kopyası)", { timeout: 60_000 }, () => {
  it("task list --json: {tasks, warnings}; satır alanları taskListFields sırasının alt dizisi, effective_model her satırda", () => {
    const h = miniHome();
    for (const args of [["task", "list", "--json"], ["task", "list", "--json", "--state", "running,blocked"], ["task", "list", "--json", "--undigested"], ["task", "list", "--json", "--limit", "2"]]) {
      const j = json(h, args);
      expect(Object.keys(j), args.join(" ")).toEqual(O.taskListKeys);
      expect(j.warnings).toEqual([]);
      for (const row of j.tasks) {
        expectOrdered(Object.keys(row), O.taskListFields.map((f: string) => (["id", "effective_model"].includes(f) ? f : `${f}?`)), `${args.join(" ")} ${row.id}`);
      }
    }
    const all = json(h, ["task", "list", "--json"]).tasks;
    const pipe = all.find((t: any) => t.kind === "pipeline");
    expect(pipe, "kb-mini'de pipeline çatısı var").toBeDefined();
    expect(json(h, ["task", "list", "--json", "--parent", pipe.id]).tasks.every((t: any) => t.parent === pipe.id)).toBe(true);
  });

  it("task idle --json: {minutes, tasks}; satır alanları tam taskIdleFields; VLAD_TEST_NOW saati sabitler", () => {
    const h = miniHome();
    const T = Date.parse("2099-01-01T00:00:00Z");
    const a = json(h, ["task", "idle", "--minutes", "0", "--json"], { VLAD_TEST_NOW: String(T) });
    const b = json(h, ["task", "idle", "--minutes", "0", "--json"], { VLAD_TEST_NOW: String(T + 60 * 60_000) });
    expect(Object.keys(a)).toEqual(O.taskIdleKeys);
    expect(a.minutes).toBe(0);
    expect(a.tasks.length, "kb-mini'de running/blocked görev var").toBeGreaterThan(0);
    for (const row of a.tasks) expect(Object.keys(row)).toEqual(O.taskIdleFields);
    const raw = json(h, ["task", "list", "--json", "--state", "running,blocked"]).tasks;
    for (const row of a.tasks) {
      const t = raw.find((x: any) => x.id === row.id);
      expect(row.idle_minutes).toBe(Math.floor((T - Date.parse(t.updated)) / 60_000));
      expect(b.tasks.find((x: any) => x.id === row.id).idle_minutes).toBe(row.idle_minutes + 60);
    }
    const sorted = [...a.tasks].sort((x: any, y: any) => y.idle_minutes - x.idle_minutes);
    expect(a.tasks.map((x: any) => x.id)).toEqual(sorted.map((x: any) => x.id));
    // geçersiz saat değeri yok sayılır: gerçek saat (2099'dan küçük idle)
    const real = json(h, ["task", "idle", "--minutes", "0", "--json"], { VLAD_TEST_NOW: "2099" });
    for (const row of real.tasks) expect(row.idle_minutes).toBeLessThan(a.tasks.find((x: any) => x.id === row.id).idle_minutes);
  });

  it("status --json --no-mark: üst anahtarlar statusKeys sırası, counts statusCounts, active = data + role_model/effective_model(+integration_worktrees), boş lint önbelleği; kb'ye yazmaz", () => {
    const h = miniHome();
    const before = treeDigest(join(h, "kb"));
    const j = json(h, ["status", "--json", "--no-mark"], { VLAD_TEST_NOW: String(Date.parse("2099-01-01T00:00:00Z")) });
    expect(treeDigest(join(h, "kb")), "--no-mark kb'ye yazmamalı").toBe(before);
    expectOrdered(Object.keys(j), O.statusKeys, "status");
    expect(Object.keys(j.counts)).toEqual(O.statusCounts);
    expect(j.newlyStalled).toEqual([]);
    expect(j.kbLint).toEqual(O.kbLintEmpty);
    const list = json(h, ["task", "list", "--json", "--full"]).tasks;
    for (const a of j.active) {
      const keys = Object.keys(a);
      const extra = keys.slice(keys.indexOf("role_model"));
      expect(extra, a.id).toEqual(a.kind === "pipeline" && "integration_worktrees" in a ? ["role_model", "effective_model", "integration_worktrees"] : ["role_model", "effective_model"]);
      expect(contract.output.statusActiveExtra.map((k: string) => k.replace(/\?$/, ""))).toEqual(expect.arrayContaining(extra));
      for (const w of a.integration_worktrees ?? []) expect(Object.keys(w)).toEqual(O.integrationWorktreeFields);
      expect(list.some((t: any) => t.id === a.id)).toBe(true);
    }
    for (const s of j.staleSummaries) expect(Object.keys(s)).toEqual(O.staleSummaryFields);
  });
});

// İkili derlendiyse (npm run build:native vlad-read): iskelet her yolda defer eder ve çıktısı TS'inkiyle aynıdır.
const BIN = join(root, "dist", "bin", process.platform === "win32" ? "vlad-read.exe" : "vlad-read");
describe.skipIf(!existsSync(BIN))("vlad-read ikilisi: defer protokolü", { timeout: 60_000 }, () => {
  it("desteklenen ve desteklenmeyen argv'de stdout + çıkış kodu TS ile aynı; VLAD_READ_TRACE=1 defer satırını stderr'e yazar", () => {
    const h = miniHome();
    const now = { VLAD_TEST_NOW: String(Date.parse("2099-01-01T00:00:00Z")) };
    for (const args of [["task", "list", "--json"], ["task", "idle", "--json"], ["status", "--json", "--no-mark"], ["task", "list", "--json", "--limit", "0"], ["decision", "list", "--json"]]) {
      const ts = cli(h, args, now);
      const rs = runSpawn(BIN, args, { env: { VLAD_HOME: h, VLAD_READ_TRACE: "1", ...now } });
      expect(rs.status, args.join(" ")).toBe(ts.status);
      expect(rs.stdout, args.join(" ")).toBe(ts.stdout);
      expect(rs.stderr.split("\n")[0], args.join(" ")).toMatch(new RegExp(`^vlad-read defer: (${contract.defer.codes.join("|")})(: |$)`));
    }
  });

  it("VLAD_READ_NODE çalıştırılamazsa çıkış 127 ve tek satır ileti", () => {
    const r = runSpawn(BIN, ["task", "list", "--json"], { env: { VLAD_HOME: miniHome(), VLAD_READ_NODE: join(tmpdir(), "yok-node-vlad-read") } });
    expect(r.status).toBe(contract.defer.nodeFailExit);
    expect(r.stdout).toBe("");
    expect(r.stderr).toMatch(/^vlad-read: node çalıştırılamadı: /);
  });
});
