import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { execArgvFor } from "../../src/approver/request.js";
import { initKey, mintOpToken, setSecretDirForTests } from "../../src/mode/token.js";
import { rmTemp } from "../helpers.js";
import { runCli } from "../support/run-cli.js";

// T20261129-10 (değişiklik turu): GERÇEK CLI + GERÇEK VMT2 ile `setup --only permissions` uçtan uca.
// Servis VMT2'yi onaylanan argv'ye bağlıyordu, çocuk genişletilmiş argv'yle başlıyordu → requireModeAuthority "argv uyuşmuyor" diyordu.
// Hepsi geçici gizli dizin + geçici CLAUDE dizini + geçici VLAD_HOME; gerçek ~/.vlad-secret, ~/.claude dokunulmaz.
let root: string, secret: string, claudeDir: string, vladHome: string;
const savedArgv = process.argv;
const APPROVED = ["setup", "--only", "permissions"];
beforeEach(() => {
  root = realpathSync(mkdtempSync(join(tmpdir(), "vlad-t10-")));
  secret = join(root, "s"); claudeDir = join(root, "claude"); vladHome = join(root, "vlad");
  mkdirSync(claudeDir, { recursive: true }); mkdirSync(join(vladHome, "dist", "hooks"), { recursive: true });
  writeFileSync(join(vladHome, "dist", "hooks", "push-guard-hook.js"), "// stub");
  writeFileSync(join(claudeDir, "settings.json"), "{}");
  setSecretDirForTests(secret); initKey();
  vi.stubEnv("VLAD_HOME", vladHome); vi.stubEnv("VLAD_KB_DIR", join(vladHome, "kb"));
});
afterEach(() => { process.argv = savedArgv; vi.unstubAllEnvs(); setSecretDirForTests(null); rmTemp(root); });
const settings = () => JSON.parse(readFileSync(join(claudeDir, "settings.json"), "utf8"));
/** Çocuğun gerçek süreçte göreceği process.argv'yi taklit eder (requireModeAuthority process.argv.slice(2) okur). */
const asChild = (argv: string[]) => { process.argv = ["node", "vlad", ...argv]; };

describe("approver: setup --only permissions gerçek CLI + gerçek VMT2 (uçtan uca)", () => {
  it("token yürütülecek (genişletilmiş) argv'ye bağlıysa kurulum geçer ve kanca yazılır", async () => {
    const argv = execArgvFor(APPROVED);
    const token = mintOpToken(argv, 60_000, new Date());
    asChild(argv);
    const r = await runCli(argv, { env: { VLAD_MODE_TOKEN: token, VLAD_CLAUDE_DIR: claudeDir, VLAD_HOME: vladHome } });
    expect(r.err).toBe(""); expect(r.code).toBe(0);
    const cmds = (settings().hooks?.PreToolUse ?? []).flatMap((e: { hooks: { command: string }[] }) => e.hooks).map((h: { command: string }) => h.command);
    expect(cmds.some((c: string) => c.includes("push-guard-hook.js"))).toBe(true);
    expect(settings().permissions.allow).toContain("Bash(git push origin vlad/*)");
    expect(existsSync(join(claudeDir, "settings.json"))).toBe(true);
  });
  it("regresyon: token onaylanan (3 öğeli) argv'ye basılırsa çocuk 'argv uyuşmuyor' ile reddeder ve settings.json değişmez", async () => {
    const token = mintOpToken(APPROVED, 60_000, new Date());
    const argv = execArgvFor(APPROVED);
    asChild(argv);
    const r = await runCli(argv, { env: { VLAD_MODE_TOKEN: token, VLAD_CLAUDE_DIR: claudeDir, VLAD_HOME: vladHome } });
    expect(r.code).not.toBe(0);
    expect(settings()).toEqual({});
  });
});
