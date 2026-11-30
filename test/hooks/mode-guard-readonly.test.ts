import { mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { checkWorkerMode } from "../../src/hooks/mode-guard.js";
import { setSecretDirForTests } from "../../src/mode/token.js";

// F-vlad-350: salt okuma/anma komutları yanlış pozitif vermez; aynı metin + yazma göstergesi reddedilir (karşıt-girdi tablosu).
// Tablo paylaşılır: Rust eşi native/push-guard/src/mode_guard.rs `readonly_table`. Yalnız geçici dizin; kanca saf (yazmaz).
const here = dirname(fileURLToPath(import.meta.url));
interface Row { kind: "allow" | "deny"; cls: string; cmd: string }
const rows: Row[] = readFileSync(join(here, "mode-guard-readonly.cases.tsv"), "utf8").split("\n")
  .filter((l) => l !== "" && !l.startsWith("#")).map((l) => { const [kind, cls, cmd] = l.split("\t"); return { kind: kind as Row["kind"], cls: cls!, cmd: cmd!.replace(/⏎/g, "\n") }; });

let root: string, vh: string, kb: string, cwd: string, sc: string;
beforeEach(() => {
  root = realpathSync(mkdtempSync(join(tmpdir(), "vlad-ro-")));
  vh = join(root, "vh"); kb = join(root, "kb"); cwd = join(root, "wt"); sc = join(root, "scratch");
  mkdirSync(join(vh, "dist", "hooks"), { recursive: true }); mkdirSync(join(cwd, "src"), { recursive: true }); mkdirSync(kb); mkdirSync(join(sc, "bench", "h"), { recursive: true });
  writeFileSync(join(kb, "mode.json"), "{}");
  setSecretDirForTests(join(root, ".vlad-secret"));
});
afterEach(() => setSecretDirForTests(null));
const sub = (c: string) => c.replace(/\$KB/g, kb).replace(/\$VH/g, vh).replace(/\$CWD/g, cwd).replace(/\$SC/g, sc);
const run = (command: string) => checkWorkerMode("Bash", { command: sub(command) }, kb, { vladHome: vh, cwd });

describe("F-vlad-350: karşıt-girdi tablosu", () => {
  it("tablo yeterince geniş: her sınıfın hem geçen hem reddedilen vakası var", () => {
    const classes = new Set(rows.map((r) => r.cls.split("-")[0]));
    for (const c of ["br", "js", "aw", "sc"]) {
      expect(rows.some((r) => r.cls.startsWith(c + "-") && r.kind === "allow"), c).toBe(true);
      expect(rows.some((r) => r.cls.startsWith(c + "-") && r.kind === "deny"), c).toBe(true);
    }
    expect(classes.has("var")).toBe(true);
    expect(rows.filter((r) => r.kind === "allow").length).toBeGreaterThanOrEqual(15); // en az 15 gerçek (denials.jsonl) yanlış pozitif
  });
  for (const r of rows.filter((x) => x.kind === "allow")) it(`geçer [${r.cls}]: ${r.cmd.slice(0, 110)}`, () => expect(run(r.cmd)).toBeNull());
  for (const r of rows.filter((x) => x.kind === "deny")) it(`reddedilir [${r.cls}]: ${r.cmd.slice(0, 110)}`, () => expect(run(r.cmd)).not.toBeNull());
});
