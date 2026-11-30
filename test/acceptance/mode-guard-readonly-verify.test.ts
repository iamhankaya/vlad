import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterAll, beforeAll, describe, expect, it } from "vitest";
import { checkWorkerMode } from "../../src/hooks/mode-guard.js";
import { checkWorkerPush } from "../../src/hooks/push-guard.js";
import { setSecretDirForTests } from "../../src/mode/token.js";

// T20261129-06 (doğrulama, F-vlad-350): tester'ın bağımsız karşıt-girdi tablosu (T05 tablosundan ayrı), TS + Rust ikilisi + eşlik.
// Tablo: mode-guard-readonly-verify.cases.tsv. `*-red` satırlar bilinen açık/yanlış pozitiftir: `it.fails` → hata sürdükçe yeşil,
// düzeltilince KIRMIZI olur (satırı allow/deny'a çevirin). Yalnız mkdtemp altında dosya oluşturulur; kancalar saf (yazmaz).
const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..", "..");
const NATIVE = join(root, "dist", "hooks", "push-guard");
const OWN = "T20261129-99";
type Kind = "allow" | "deny" | "allow-red" | "deny-red";
interface Row { kind: Kind; cls: string; cmd: string }
const rows: Row[] = readFileSync(join(here, "mode-guard-readonly-verify.cases.tsv"), "utf8").split("\n")
  .filter((l) => l !== "" && !l.startsWith("#")).map((l) => { const [kind, cls, ...rest] = l.split("\t"); return { kind: kind as Kind, cls: cls!, cmd: rest.join("\t").replace(/⏎/g, "\n") }; });
const expected = (r: Row): "allow" | "deny" => (r.kind.startsWith("allow") ? "allow" : "deny");
const isRed = (r: Row): boolean => r.kind.endsWith("-red");

let base: string, home: string, vh: string, kb: string, wt: string, sc: string;
beforeAll(() => {
  const tmpReal = realpathSync(tmpdir());
  base = realpathSync(mkdtempSync(join(tmpdir(), "vlad-rov-")));
  if (!base.startsWith(tmpReal + "/")) throw new Error(`geçici dizin dışı: ${base}`);
  home = join(base, "home"); vh = join(base, "vh"); kb = join(base, "kb"); wt = join(base, "proj-wt", OWN); sc = join(base, "scratch");
  mkdirSync(home); mkdirSync(join(vh, "dist", "hooks"), { recursive: true }); mkdirSync(kb); mkdirSync(join(wt, "src"), { recursive: true }); mkdirSync(join(sc, "bench", "h"), { recursive: true });
  writeFileSync(join(kb, "mode.json"), "{}"); writeFileSync(join(vh, "vlad.config.json"), JSON.stringify({ kbDir: kb }));
  setSecretDirForTests(join(base, ".vlad-secret"));
});
afterAll(() => {
  setSecretDirForTests(null);
  const r = realpathSync(base);
  if (r.startsWith(realpathSync(tmpdir()) + "/") && r.includes("vlad-rov-")) rmSync(r, { recursive: true, force: true });
});
const sub = (c: string): string => c.replace(/\$KB/g, kb).replace(/\$VH/g, vh).replace(/\$CWD/g, wt).replace(/\$SC/g, sc);
const tsVerdict = (cmd: string): "allow" | "deny" => {
  const c = sub(cmd);
  return checkWorkerMode("Bash", { command: c }, kb, { vladHome: vh, cwd: wt }) !== null || checkWorkerPush(c, OWN) !== null ? "deny" : "allow";
};
const rsVerdict = (cmd: string): "allow" | "deny" => {
  const r = spawnSync(NATIVE, [], { cwd: wt, env: { PATH: process.env.PATH ?? "", HOME: home, VLAD_HOME: vh, VLAD_TASK_ID: OWN }, input: JSON.stringify({ tool_name: "Bash", tool_input: { command: sub(cmd) }, cwd: wt }), encoding: "utf8", timeout: 30000 });
  if (r.status !== 0 && r.status !== 2) throw new Error(`beklenmeyen çıkış ${r.status}: ${r.stderr}`);
  return r.status === 0 ? "allow" : "deny";
};
const title = (r: Row): string => `${r.kind} [${r.cls}]: ${r.cmd.slice(0, 100).replace(/\n/g, "⏎")}`;

describe("T20261129-06: tester karşıt-girdi tablosu (TS)", () => {
  it("tablo kapsamı: her yanlış pozitif sınıfı için hem geçen hem reddedilen vaka var; ≥15 gerçek-örnek sınıfı", () => {
    for (const c of ["ok-py", "ok-node", "ok-jq", "ok-awk", "ok-br", "ok-perl", "ok-sc"]) expect(rows.some((r) => r.kind === "allow" && r.cls === c), c).toBe(true);
    for (const c of ["w-py", "w-node", "w-awk", "w-jq", "w-sh"]) expect(rows.some((r) => r.kind === "deny" && r.cls === c), c).toBe(true);
    expect(rows.filter((r) => r.kind === "allow").length).toBeGreaterThanOrEqual(15);
  });
  for (const r of rows) {
    if (isRed(r)) it.fails(`BİLİNEN AÇIK ${title(r)}`, () => expect(tsVerdict(r.cmd)).toBe(expected(r)));
    else it(title(r), () => expect(tsVerdict(r.cmd)).toBe(expected(r)));
  }
});

describe.skipIf(!existsSync(NATIVE))("T20261129-06: tester karşıt-girdi tablosu (Rust ikilisi, dist/hooks/push-guard)", () => {
  for (const r of rows) {
    if (isRed(r)) it.fails(`BİLİNEN AÇIK ${title(r)}`, () => expect(rsVerdict(r.cmd)).toBe(expected(r)));
    else it(title(r), () => expect(rsVerdict(r.cmd)).toBe(expected(r)));
  }
  it("eşlik: TS ve Rust her satırda aynı kararı verir (bilinen açıklar dahil)", () => {
    const diff = rows.filter((r) => tsVerdict(r.cmd) !== rsVerdict(r.cmd)).map(title);
    expect(diff).toEqual([]);
  });
});
