import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { spawn } from "node:child_process";
import { tmpdir } from "node:os";
import { pathToFileURL } from "node:url";
import { join } from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { HUNTER_LABEL, HUNTER_STEP_TIMEOUT_MS, createHunterInstaller, spawnBounded, type HunterRun } from "../../src/history/launchd.js";
import type { Launchctl } from "../../src/approver/launchd.js";

// T20261128-09: `vlad hunter install|uninstall|status` kurucusu. Gerçek cargo/hunter/launchctl çalışmaz: hepsi sahte, ev dizini geçici.
let tmp: string, home: string, repo: string, cargo: string, hunterBin: string;
const PLIST_BODY = `<?xml version="1.0"?><plist><dict><key>Label</key><string>${HUNTER_LABEL}</string></dict></plist>\n`;

beforeEach(() => {
  tmp = mkdtempSync(join(tmpdir(), "vlad-hunter-ld-"));
  home = join(tmp, "home");
  repo = join(tmp, "hunter-repo");
  mkdirSync(repo, { recursive: true });
  writeFileSync(join(repo, "Cargo.toml"), "[package]\nname = \"hunter\"\n");
  mkdirSync(join(home, ".cargo", "bin"), { recursive: true });
  cargo = join(home, ".cargo", "bin", "cargo");
  hunterBin = join(home, ".cargo", "bin", "hunter");
  writeFileSync(cargo, "#!/bin/sh\nexit 0\n");
  chmodSync(cargo, 0o755);
});
afterEach(() => { rmSync(tmp, { recursive: true, force: true }); });

type Call = { cmd: string; args: string[]; env: NodeJS.ProcessEnv; timeoutMs: number };
/** Sahte süreç çalıştırıcı: cargo install hunter ikilisini "kurar", `watch --install-plist` dosyayı yazar. */
function fakeRun(o: { indexExists?: boolean; fail?: string; noBinary?: boolean } = {}): { run: HunterRun; calls: Call[] } {
  const calls: Call[] = [];
  const run: HunterRun = async (cmd, args, opts) => {
    calls.push({ cmd, args, env: opts.env, timeoutMs: opts.timeoutMs });
    const key = cmd === cargo ? "cargo" : args[0]!;
    if (o.fail === key) return { code: 101, stdout: "", stderr: `${key} patladı`, timedOut: false };
    if (cmd === cargo && !o.noBinary) { writeFileSync(hunterBin, "#!/bin/sh\n"); chmodSync(hunterBin, 0o755); }
    if (args[0] === "stats") return o.indexExists ? { code: 0, stdout: JSON.stringify({ schema: 1, watch: { running: true, pid: 7, lag_ms: 2000 } }), stderr: "", timedOut: false } : { code: 1, stdout: "", stderr: "dizin yok", timedOut: false };
    if (args[0] === "watch" && args[1] === "--install-plist") writeFileSync(args[2]!, PLIST_BODY);
    return { code: 0, stdout: "", stderr: "", timedOut: false };
  };
  return { run, calls };
}
const fakeLc = (fail?: string): { lc: Launchctl; calls: string[][] } => {
  const calls: string[][] = [];
  return { calls, lc: async (a) => { calls.push(a); return a[0] === fail ? { code: 5, stdout: "", stderr: "olmadı" } : { code: 0, stdout: a[0] === "print" ? "state = running" : "", stderr: "" }; } };
};
const env = (): NodeJS.ProcessEnv => ({ PATH: "/usr/bin:/bin", HOME: home, VLAD_MODE_TOKEN: "VMT2.sizmamali" });
const plistPath = (): string => join(home, "Library", "LaunchAgents", `${HUNTER_LABEL}.plist`);

describe("hunter launchd kurucusu", () => {
  it("install: cargo install --path <repo> (CARGO_BUILD_JOBS=2), dizin yoksa ilk index, plist üretip bootstrap eder", async () => {
    const r = fakeRun(), l = fakeLc();
    const steps = await createHunterInstaller({ run: r.run, launchctl: l.lc, homeDir: home, env: env() }).install({ repo });
    expect(r.calls.map((c) => [c.cmd, ...c.args.slice(0, 2)])).toEqual([
      [cargo, "install", "--path"], [hunterBin, "stats", "--json"], [hunterBin, "index", "--quiet"], [hunterBin, "watch", "--install-plist"],
    ]);
    expect(r.calls[0]!.args).toEqual(["install", "--path", repo]);
    expect(r.calls[0]!.env.CARGO_BUILD_JOBS).toBe("2");
    expect(r.calls[0]!.timeoutMs).toBe(HUNTER_STEP_TIMEOUT_MS.cargo);
    expect(r.calls[2]!.timeoutMs).toBe(HUNTER_STEP_TIMEOUT_MS.index);
    for (const c of r.calls) expect(c.env.VLAD_MODE_TOKEN, "onay belirteci torunlara geçmez").toBeUndefined();
    expect(r.calls[0]!.env.PATH!.split(":")[0]).toBe(join(home, ".cargo", "bin"));
    const uid = process.getuid?.() ?? 501;
    expect(l.calls).toEqual([["bootout", `gui/${uid}/${HUNTER_LABEL}`], ["bootstrap", `gui/${uid}`, plistPath()]]);
    expect(readFileSync(plistPath(), "utf8")).toBe(PLIST_BODY);
    expect(statSync(plistPath()).mode & 0o777).toBe(0o600);
    expect(steps.join("\n")).toMatch(/cargo install/);
    expect(steps.join("\n")).toMatch(/ilk dizin/);
    expect(existsSync(r.calls[3]!.args[2]!), "geçici plist temizlenir").toBe(false);
  });

  it("yeniden kurulum: dizin varsa index atlanır, var olan plist ezilir ve servis bootout+bootstrap ile yeni ikiliyle başlar", async () => {
    mkdirSync(join(home, "Library", "LaunchAgents"), { recursive: true });
    writeFileSync(plistPath(), "eski");
    const r = fakeRun({ indexExists: true }), l = fakeLc();
    const steps = await createHunterInstaller({ run: r.run, launchctl: l.lc, homeDir: home, env: env() }).install({ repo });
    expect(r.calls.map((c) => c.args[0])).toEqual(["install", "stats", "watch"]);
    expect(readFileSync(plistPath(), "utf8")).toBe(PLIST_BODY);
    expect(l.calls.map((c) => c[0])).toEqual(["bootout", "bootstrap"]);
    expect(steps.join("\n")).toMatch(/dizin var/);
  });

  it("repo yoksa, cargo bulunamazsa ya da cargo install başarısızsa hiçbir launchd adımı yapılmaz", async () => {
    const l = fakeLc();
    const inst = (r: HunterRun, e = env()) => createHunterInstaller({ run: r, launchctl: l.lc, homeDir: home, env: e });
    await expect(inst(fakeRun().run).install({ repo: join(tmp, "yok") })).rejects.toThrow(/hunter reposu yok/);
    rmSync(cargo);
    await expect(inst(fakeRun().run).install({ repo })).rejects.toThrow(/cargo bulunamadı/);
    writeFileSync(cargo, "#!/bin/sh\n"); chmodSync(cargo, 0o755);
    await expect(inst(fakeRun({ fail: "cargo" }).run).install({ repo })).rejects.toThrow(/cargo install başarısız \(101\).*cargo patladı/);
    await expect(inst(fakeRun({ noBinary: true }).run).install({ repo })).rejects.toThrow(/hunter ikilisi yok/);
    await expect(inst(fakeRun({ fail: "index" }).run).install({ repo })).rejects.toThrow(/hunter index başarısız/);
    await expect(inst(fakeRun({ fail: "watch" }).run).install({ repo })).rejects.toThrow(/plist üretilemedi/);
    expect(l.calls).toEqual([]);
    expect(existsSync(plistPath())).toBe(false);
  });

  it("stats 'dizin yok' dışında bir nedenle başarısızsa index çalıştırılmaz, kurulum durur (watch kilidi tutuyor olabilir)", async () => {
    const calls: string[] = [];
    const run: HunterRun = async (cmd, args) => {
      calls.push(args[0]!);
      if (cmd === cargo) { writeFileSync(hunterBin, "#!/bin/sh\n"); chmodSync(hunterBin, 0o755); }
      return args[0] === "stats" ? { code: 1, stdout: "", stderr: "G/Ç hatası: disk", timedOut: false } : { code: 0, stdout: "", stderr: "", timedOut: false };
    };
    const l = fakeLc();
    await expect(createHunterInstaller({ run, launchctl: l.lc, homeDir: home, env: env() }).install({ repo })).rejects.toThrow(/hunter stats başarısız.*G\/Ç/);
    expect(calls).toEqual(["install", "stats"]);
    expect(l.calls).toEqual([]);
  });

  it("gerçek çalıştırıcı: zaman aşımında süreç grubu (torunlar dahil) öldürülür; çıktı kuyruğu sınırlı", async () => {
    const pidFile = join(tmp, "torun.pid");
    // torun: arka planda uzun uyku; pid'i dosyaya yazar (yalnız geçici dizin)
    const r = await spawnBounded("/bin/sh", ["-c", `sleep 30 & echo $! > '${pidFile}'; printf '%5000s' x; wait`], { env: { PATH: "/usr/bin:/bin" }, timeoutMs: 300 });
    expect(r.timedOut).toBe(true);
    expect(r.stdout.length).toBeLessThanOrEqual(8000);
    const pid = Number(readFileSync(pidFile, "utf8").trim());
    let alive = true;
    for (let i = 0; i < 50 && alive; i++) { try { process.kill(pid, 0); await new Promise((res) => setTimeout(res, 100)); } catch { alive = false; } }
    expect(alive, "torun süreç öldürülmeli").toBe(false);
    const ok = await spawnBounded("/bin/sh", ["-c", "echo merhaba; exit 3"], { env: { PATH: "/usr/bin:/bin" }, timeoutMs: 10_000 });
    expect(ok).toMatchObject({ code: 3, timedOut: false, stdout: "merhaba\n" });
  });

  // K1 + Codex P2 (değişiklik isteği): approver iptali vlad'ın süreç grubunu öldürür; spawnBounded'ın ayrı (detached) grubu yetim kalmamalı.
  // Ara node süreci = vlad; SIGTERM/SIGINT alınca etkin alt grubu öldürüp çıkmalı. Gerçek süreçler yalnız geçici dizinde (sh + sleep).
  for (const sig of ["SIGTERM", "SIGINT"] as const) {
    it(`gerçek çalıştırıcı: ara süreç ${sig} alınca ayrı gruptaki torun da ölür, ara süreç çıkar`, async () => {
      const pidFile = join(tmp, "torun.pid");
      const script = join(tmp, "ara.mjs");
      const mod = pathToFileURL(join(import.meta.dirname, "..", "..", "dist", "history", "launchd.js")).href;
      writeFileSync(script, `const { spawnBounded } = await import(${JSON.stringify(mod)});
await spawnBounded("/bin/sh", ["-c", "sleep 30 & echo $! > " + JSON.stringify(${JSON.stringify(pidFile)}) + "; wait"], { env: { PATH: "/usr/bin:/bin" }, timeoutMs: 60000 });
process.exit(0);
`);
      const ara = spawn(process.execPath, [script], { stdio: "ignore", env: { PATH: "/usr/bin:/bin" } });
      const exited = new Promise<{ code: number | null; signal: NodeJS.Signals | null }>((res) => ara.on("exit", (code, signal) => res({ code, signal })));
      for (let i = 0; i < 100 && !existsSync(pidFile); i++) await new Promise((res) => setTimeout(res, 50));
      const pid = Number(readFileSync(pidFile, "utf8").trim());
      expect(pid).toBeGreaterThan(0);
      ara.kill(sig);
      const r = await Promise.race([exited, new Promise<"asılı">((res) => setTimeout(() => res("asılı"), 8000))]);
      expect(r, "ara süreç sinyalden sonra çıkmalı").not.toBe("asılı");
      let alive = true;
      for (let i = 0; i < 50 && alive; i++) { try { process.kill(pid, 0); await new Promise((res) => setTimeout(res, 100)); } catch { alive = false; } }
      if (alive) { try { process.kill(pid, "SIGKILL"); } catch { /* yok */ } } // test sızıntı bırakmasın
      expect(alive, "torun yetim kalmamalı").toBe(false);
    }, 20_000);
  }

  it("cargo zaman aşımı açıkça raporlanır", async () => {
    const run: HunterRun = async () => ({ code: null, stdout: "", stderr: "", timedOut: true });
    await expect(createHunterInstaller({ run, launchctl: fakeLc().lc, homeDir: home, env: env() }).install({ repo })).rejects.toThrow(/zaman aşımı/);
  });

  it("bootstrap başarısızsa plist geri alınır", async () => {
    const l = fakeLc("bootstrap");
    await expect(createHunterInstaller({ run: fakeRun().run, launchctl: l.lc, homeDir: home, env: env() }).install({ repo })).rejects.toThrow(/bootstrap başarısız.*plist kaldırıldı, watch servisi kurulu değil/);
    expect(existsSync(plistPath())).toBe(false);
  });

  it("uninstall: bootout + plist silinir; ikili ve dizin kalır; yüklü değilse de başarılı", async () => {
    mkdirSync(join(home, "Library", "LaunchAgents"), { recursive: true });
    writeFileSync(plistPath(), PLIST_BODY);
    writeFileSync(hunterBin, "x");
    const l = fakeLc();
    const steps = await createHunterInstaller({ run: fakeRun().run, launchctl: l.lc, homeDir: home, env: env() }).uninstall();
    expect(l.calls.map((c) => c[0])).toEqual(["bootout"]);
    expect(existsSync(plistPath())).toBe(false);
    expect(existsSync(hunterBin)).toBe(true);
    expect(steps.join("\n")).toMatch(/plist silindi/);
    const notLoaded: Launchctl = async () => ({ code: 3, stdout: "", stderr: "No such process" });
    await expect(createHunterInstaller({ run: fakeRun().run, launchctl: notLoaded, homeDir: home, env: env() }).uninstall()).resolves.toBeTruthy();
    const broken: Launchctl = async () => ({ code: 5, stdout: "", stderr: "olmadı" });
    writeFileSync(plistPath(), PLIST_BODY);
    await expect(createHunterInstaller({ run: fakeRun().run, launchctl: broken, homeDir: home, env: env() }).uninstall()).rejects.toThrow(/plist silinmedi/);
    expect(existsSync(plistPath())).toBe(true);
  });

  it("status: salt okuma (launchctl print + hunter stats --json watch alanı)", async () => {
    const r = fakeRun({ indexExists: true }), l = fakeLc();
    const inst = createHunterInstaller({ run: r.run, launchctl: l.lc, homeDir: home, env: env() });
    expect(await inst.status()).toMatchObject({ installed: false, running: false, watch: null });
    mkdirSync(join(home, "Library", "LaunchAgents"), { recursive: true });
    writeFileSync(plistPath(), PLIST_BODY);
    writeFileSync(hunterBin, "#!/bin/sh\n"); chmodSync(hunterBin, 0o755);
    const s = await inst.status();
    expect(s).toMatchObject({ installed: true, running: true, detail: "çalışıyor", bin: hunterBin, watch: { running: true, pid: 7 } });
    expect(l.calls.every((c) => c[0] === "print")).toBe(true);
    expect(r.calls.every((c) => c.args[0] === "stats")).toBe(true);
  });

  it("test ortamında enjekte edilmeyen ev dizini/launchctl/çalıştırıcı reddedilir (gerçek launchd/cargo'ya dokunulmaz)", async () => {
    await expect(createHunterInstaller({ run: fakeRun().run, launchctl: fakeLc().lc, env: env() }).install({ repo })).rejects.toThrow(/test ortamı/);
    await expect(createHunterInstaller({ run: fakeRun().run, homeDir: home, env: env() }).install({ repo })).rejects.toThrow(/test ortamı/);
    await expect(createHunterInstaller({ launchctl: fakeLc().lc, homeDir: home, env: env() }).install({ repo })).rejects.toThrow(/test ortamı/);
    await expect(createHunterInstaller({ run: fakeRun().run, homeDir: home, env: env() }).uninstall()).rejects.toThrow(/test ortamı/);
  });
});
