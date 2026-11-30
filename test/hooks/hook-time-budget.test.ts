import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { checkWorkerMode } from "../../src/hooks/mode-guard.js";
import { checkWorkerPush, MAX_WORKER_CMD } from "../../src/hooks/push-guard.js";
import { setSecretDirForTests } from "../../src/mode/token.js";
import { spawnGuarded } from "../support/spawn-vlad.js";

// F-vlad-426/427 (T20261130-03): 16 KB sınırın altındaki en kötü girdiler kancada < 2 sn (10 sn kanca zaman aşımı fail-open).
// Tablo paylaşılır: Rust eşi native/push-guard/src/mode_guard.rs `time_budget_table`. Yalnız geçici dizin; kanca saf (yazmaz).
// Süre eşiği: hedef < 1 sn; 2 sn = yük altındaki gate/CI makine payı (kabul kriteri).
const BUDGET_MS = 2000;
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const RS = join(root, "dist", "hooks", process.platform === "win32" ? "push-guard.exe" : "push-guard");
const ID = "T20261129-99";

interface Case { name: string; expect: "any" | "allow" | "deny"; cmd: string }
const lines = readFileSync(join(here, "hook-time-budget.cases.tsv"), "utf8").split("\n").filter((l) => l !== "" && !l.startsWith("#")).map((l) => l.split("\t"));
const LIMIT = MAX_WORKER_CMD - 40;
const fit = (s: string): string => (s.length > LIMIT ? s.slice(0, LIMIT) + "; echo done" : s);
const nl = (s: string): string => s.replace(/⏎/g, "\n");
function rep(parts: string[]): string {
  let out = "";
  for (const p of parts) {
    const m = /^(fill|\d+)([*+])(.*)$/s.exec(p);
    if (!m) { out += (out ? " " : "") + nl(p); continue; }
    const [, n, sep, unit] = m as unknown as [string, string, string, string];
    const max = n === "fill" ? Infinity : Number(n);
    let s = "";
    for (let i = 0; i < max && out.length + s.length <= LIMIT; i++) s += (i > 0 && sep === "*" ? " " : "") + nl(unit).replace(/\{i\}/g, String(i));
    out += (out ? " " : "") + s;
  }
  return fit(out);
}
// mulberry32 (Rust testindeki eşiyle bit bit aynı)
function rng(seed: number): () => number {
  let s = seed >>> 0;
  return () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}
const frags = lines.filter((l) => l[0] === "frag").map((l) => nl(l[3]!));
const cases: Case[] = [];
for (const l of lines) {
  if (l[0] === "rep") cases.push({ name: l[1]!, expect: l[2] as Case["expect"], cmd: rep(l.slice(3)) });
  else if (l[0] === "rand") {
    const r = rng(Number(l[1]));
    for (let k = 0; k < Number(l[3]); k++) {
      let s = "";
      for (let i = 0; s.length <= LIMIT; i++) s += (i > 0 ? " " : "") + frags[Math.floor(r() * frags.length)]!.replace(/\{i\}/g, String(i));
      cases.push({ name: `rand-${l[1]}-${k}`, expect: l[2] as Case["expect"], cmd: fit(s) });
    }
  } else if (l[0] !== "frag") throw new Error(`bilinmeyen tür: ${l[0]}`);
}

let tmp: string, kb: string, vh: string, cwd: string, home: string;
beforeAll(() => {
  tmp = realpathSync(mkdtempSync(join(tmpdir(), "vlad-tb-")));
  kb = join(tmp, "kb"); vh = join(tmp, "vh"); cwd = join(tmp, "repo-wt", ID); home = join(tmp, "home");
  for (const d of [kb, join(vh, "dist", "hooks"), cwd, home]) mkdirSync(d, { recursive: true });
  setSecretDirForTests(join(tmp, ".vlad-secret"));
});
afterAll(() => {
  setSecretDirForTests(null);
  if (tmp && realpathSync(tmp).startsWith(realpathSync(tmpdir()) + "/")) rmSync(tmp, { recursive: true, force: true });
});

describe("F-vlad-426/427: kanca zaman bütçesi tablosu", () => {
  it("tablo: her girdi sınırın altında, rastgele üreteç ve deterministik satırlar var", () => {
    expect(cases.length).toBeGreaterThan(60);
    for (const c of cases) expect(c.cmd.length, c.name).toBeLessThanOrEqual(MAX_WORKER_CMD);
    expect(cases.filter((c) => c.name.startsWith("rand-")).length).toBeGreaterThanOrEqual(32);
  });
  for (const c of cases) {
    it(`TS ${c.name}: < ${BUDGET_MS} ms${c.expect === "any" ? "" : ` ve ${c.expect}`}`, () => {
      const t = performance.now();
      checkWorkerPush(c.cmd, ID);
      const r = checkWorkerMode("Bash", { command: c.cmd }, kb, { vladHome: vh, cwd });
      expect(performance.now() - t, c.name).toBeLessThan(BUDGET_MS);
      if (c.expect === "deny") expect(r, c.name).not.toBeNull();
      if (c.expect === "allow") expect(r, c.name).toBeNull();
    }, 60_000);
  }
  // Rust yayın ikilisi (npm run build:native); gate yerli derlemeyi kurmaz → ikili yoksa atlanır (Rust süreç içi eşi cargo test'te koşar)
  it.skipIf(!existsSync(RS))("Rust ikilisi: her girdi kanca olarak < 2 sn (süreç başlatma dahil)", () => {
    const env = { PATH: process.env.PATH, HOME: home, VLAD_HOME: vh, VLAD_KB_DIR: kb, VLAD_TASK_ID: ID };
    const slow: string[] = [];
    for (const c of cases) {
      const t = performance.now();
      const r = spawnGuarded(RS, [], { input: JSON.stringify({ tool_name: "Bash", tool_input: { command: c.cmd }, cwd }), env, cwd, timeout: 20_000 });
      const ms = performance.now() - t;
      if (ms >= BUDGET_MS || r.status === null) slow.push(`${c.name}: ${Math.round(ms)} ms (${r.status ?? r.signal})`);
      if (c.expect === "deny" && r.status !== 2) slow.push(`${c.name}: ret bekleniyordu, çıkış ${r.status}`);
    }
    expect(slow).toEqual([]);
  }, 300_000);
});
