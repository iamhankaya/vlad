import { spawn } from "node:child_process";
import { accessSync, chmodSync, constants, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { execFile } from "node:child_process";
import type { Launchctl } from "../approver/launchd.js";
import { assertTestLaunchctlInjected, assertTestSafeLaunchd, guardLaunchctl, inTestEnv, launchdHome } from "../launchd-guard.js";

/**
 * `vlad hunter install|uninstall|status` (T20261128-09): hunter (oturum kayıtları arama motoru, ayrı Rust reposu) ikilisini cargo ile kurar
 * ve `hunter watch` canlı dizinini launchd işi `dev.hunter.watch` olarak başlatır. Plist'i hunter kendisi üretir (`watch --install-plist`;
 * ProgramArguments = kurulan ikili); burada yalnız geçici dosyadan LaunchAgents'a kopyalanır ve bootstrap edilir.
 * Yeniden kurulum: `cargo install --path` her çağrıda derleyip kurar (cargo belgesi: --path kurulumları hep yeniden derlenir), plist ezilir,
 * bootout + bootstrap watch'ı yeni ikiliyle yeniden başlatır; dizin varsa yeniden dizinlenmez. Kaldırma yalnız servisi kaldırır (ikili ve dizin kalır).
 */
export const HUNTER_LABEL = "dev.hunter.watch";
/** Telefon onaylı yürütme bütçesi (src/approver/exec.ts): adım süreleri toplamı bundan küçük kalmalı (test sınar). */
export const HUNTER_INSTALL_BUDGET_MS = 60 * 60_000;
/** cargo: ilk derleme 2 iş parçacığıyla dakikalar sürer; index: ilk tam dizin (yüz binlerce satır); short: stats/plist üretimi. */
export const HUNTER_STEP_TIMEOUT_MS = { cargo: 35 * 60_000, index: 20 * 60_000, short: 60_000 } as const;
const OUTPUT_TAIL = 2000;
/** hunter `NoIndex` hatası: metin "dizin yok: …", `--json` kodu `no_index` (hunter src/error.rs). */
const NO_INDEX = /no_index|dizin yok/;
const FORWARDED: readonly NodeJS.Signals[] = ["SIGTERM", "SIGINT", "SIGHUP"];

export type HunterRun = (cmd: string, args: string[], o: { env: NodeJS.ProcessEnv; timeoutMs: number }) => Promise<{ code: number | null; stdout: string; stderr: string; timedOut: boolean }>;

export interface HunterInstaller {
  install(c: { repo: string }): Promise<string[]>;
  uninstall(): Promise<string[]>;
  status(): Promise<{ installed: boolean; running: boolean; detail: string; bin: string | null; watch: unknown }>;
}

export interface HunterInstallerDeps {
  run?: HunterRun;
  launchctl?: Launchctl;
  /** Ana dizin: plist `<homeDir>/Library/LaunchAgents`, cargo `<homeDir>/.cargo` (testte geçici dizin). */
  homeDir?: string;
  /** cargo/hunter arama ve alt süreç ortamı (varsayılan process.env). */
  env?: NodeJS.ProcessEnv;
}

/** Çıktıyı sınırlı tutar (cargo stderr'i uzun olabilir; execFile maxBuffer aşımı süreci öldürürdü): her akışın son OUTPUT_TAIL karakteri. */
export const spawnBounded: HunterRun = (cmd, args, o) => new Promise((resolve) => {
  const keep = { out: "", err: "" };
  let timedOut = false;
  // ayrı süreç grubu: zaman aşımında cargo'nun rustc torunları da öldürülür (approver/exec.ts ile aynı ilke)
  const child = spawn(cmd, args, { env: o.env, stdio: ["ignore", "pipe", "pipe"], detached: true });
  const killGroup = (sig: NodeJS.Signals): void => { try { if (child.pid) process.kill(-child.pid, sig); } catch { /* grup yok */ } };
  const add = (k: "out" | "err") => (c: Buffer) => { keep[k] = (keep[k] + c.toString("utf8")).slice(-OUTPUT_TAIL * 4); };
  child.stdout.on("data", add("out"));
  child.stderr.on("data", add("err"));
  let grace: NodeJS.Timeout | undefined;
  const t = setTimeout(() => { timedOut = true; killGroup("SIGTERM"); grace = setTimeout(() => killGroup("SIGKILL"), 5000); }, o.timeoutMs);
  // K1/Codex P2: ayrı grup, çağıranın grubuna gönderilen sinyali (approver iptali/zaman aşımı → vlad grubuna SIGTERM, terminalde Ctrl-C) almaz.
  // Sinyal gelince etkin alt grubu öldür ve çık (dinleyici Node'un varsayılan çıkışını kaldırdığı için çıkış burada). Grace 1 sn < approver'ın 5 sn SIGKILL payı.
  const onSignal = (sig: NodeJS.Signals): void => {
    killGroup("SIGTERM");
    setTimeout(() => { killGroup("SIGKILL"); process.exit(128 + (sig === "SIGINT" ? 2 : sig === "SIGHUP" ? 1 : 15)); }, 1000);
  };
  for (const s of FORWARDED) process.on(s, onSignal);
  const done = (code: number | null, extra = ""): void => {
    for (const s of FORWARDED) process.off(s, onSignal);
    clearTimeout(t); if (grace) clearTimeout(grace);
    if (timedOut) killGroup("SIGKILL"); // SIGTERM'i yok sayan torun kalmasın
    resolve({ code, stdout: keep.out, stderr: keep.err + extra, timedOut });
  };
  child.on("error", (e) => done(null, e.message));
  child.on("close", (code) => done(code));
});

const rawLaunchctl: Launchctl = (args) => new Promise((resolve) => {
  execFile("launchctl", args, (err, stdout, stderr) => {
    const c = (err as { code?: unknown } | null)?.code;
    resolve({ code: !err ? 0 : typeof c === "number" ? c : 1, stdout: String(stdout), stderr: String(stderr) });
  });
});

const notLoaded = (r: { code: number; stderr: string }): boolean => r.code === 3 || r.code === 113 || /no such process|could not find (specified )?service/i.test(r.stderr);
const isExec = (p: string): boolean => { try { if (!statSync(p).isFile()) return false; accessSync(p, constants.X_OK); return true; } catch { return false; } };
const tail = (s: string): string => s.trim().slice(-OUTPUT_TAIL);

export function createHunterInstaller(o: HunterInstallerDeps = {}): HunterInstaller {
  const env = o.env ?? process.env;
  const home = o.homeDir ?? launchdHome(env);
  const lc = o.launchctl ?? guardLaunchctl(rawLaunchctl);
  const plistDir = join(home, "Library", "LaunchAgents");
  const plist = join(plistDir, `${HUNTER_LABEL}.plist`);
  const target = `gui/${process.getuid?.() ?? 501}`;
  const cargoRoot = env.CARGO_INSTALL_ROOT || env.CARGO_HOME || join(home, ".cargo");
  const cargoBin = join(env.CARGO_HOME || join(home, ".cargo"), "bin");
  const hunterBin = join(cargoRoot, "bin", "hunter");
  const guard = (): void => {
    assertTestSafeLaunchd({ plistDir, injected: o.homeDir !== undefined });
    assertTestLaunchctlInjected(o.launchctl !== undefined);
    if (inTestEnv() && !o.run) throw new Error("test ortamı: gerçek cargo/hunter çalıştırma reddedildi (sahte run enjekte et)");
  };
  const run = (cmd: string, args: string[], timeoutMs: number) => {
    // onay belirteci (VMT2) torun süreçlere geçmez; launchd/approver ortamında PATH'te olmayan ~/.cargo/bin öne eklenir
    const { VLAD_MODE_TOKEN: _t, ...rest } = env;
    const childEnv: NodeJS.ProcessEnv = { ...rest, PATH: [cargoBin, env.PATH ?? ""].filter(Boolean).join(delimiter), CARGO_BUILD_JOBS: "2" };
    return (o.run ?? spawnBounded)(cmd, args, { env: childEnv, timeoutMs });
  };
  const fail = (what: string, r: { code: number | null; stderr: string; timedOut: boolean }): Error =>
    new Error(r.timedOut ? `${what} zaman aşımı` : `${what} başarısız (${r.code ?? "-"}): ${tail(r.stderr)}`);
  const findCargo = (): string | null => {
    for (const d of (env.PATH ?? "").split(delimiter)) if (d && isExec(join(d, "cargo"))) return join(d, "cargo");
    return isExec(join(cargoBin, "cargo")) ? join(cargoBin, "cargo") : null;
  };
  return {
    async install(c) {
      guard();
      if (!existsSync(join(c.repo, "Cargo.toml"))) throw new Error(`hunter reposu yok: ${c.repo} (Cargo.toml bulunamadı; vlad.config.json "hunterRepo" ile değiştirilir)`);
      const cargo = findCargo();
      if (!cargo) throw new Error(`cargo bulunamadı (PATH ve ${cargoBin}); rustup ile Rust kurun`);
      const steps: string[] = [];
      const ci = await run(cargo, ["install", "--path", c.repo], HUNTER_STEP_TIMEOUT_MS.cargo);
      if (ci.code !== 0) throw fail("cargo install", ci);
      if (!isExec(hunterBin)) throw new Error(`cargo install bitti ama hunter ikilisi yok: ${hunterBin}`);
      steps.push(`cargo install --path ${c.repo} → ${hunterBin}`);
      const st = await run(hunterBin, ["stats", "--json"], HUNTER_STEP_TIMEOUT_MS.short);
      if (st.code === 0) steps.push("dizin var; yeniden dizinlenmedi");
      else if (!NO_INDEX.test(st.stderr)) throw fail("hunter stats", st); // G/Ç, bozuk dizin…: index çalışan watch'ın kilidine (75) takılırdı
      else {
        const ix = await run(hunterBin, ["index", "--quiet", "--threads", "2"], HUNTER_STEP_TIMEOUT_MS.index);
        if (ix.code !== 0) throw fail("hunter index", ix);
        steps.push("ilk dizin kuruldu (hunter index)");
      }
      const tmp = mkdtempSync(join(tmpdir(), "vlad-hunter-plist-"));
      try {
        const gen = join(tmp, `${HUNTER_LABEL}.plist`);
        const w = await run(hunterBin, ["watch", "--install-plist", gen], HUNTER_STEP_TIMEOUT_MS.short);
        if (w.code !== 0 || !existsSync(gen)) throw fail("plist üretilemedi: hunter watch --install-plist", w);
        const body = readFileSync(gen, "utf8");
        if (!body.includes(`<string>${HUNTER_LABEL}</string>`)) throw new Error(`plist üretilemedi: beklenen etiket (${HUNTER_LABEL}) yok`);
        mkdirSync(plistDir, { recursive: true });
        await lc(["bootout", `${target}/${HUNTER_LABEL}`]); // yoksa hata normal (yeniden kurulum: eski watch durur)
        writeFileSync(plist, body, { mode: 0o600 });
        chmodSync(plist, 0o600);
        const b = await lc(["bootstrap", target, plist]);
        if (b.code !== 0) {
          rmSync(plist, { force: true });
          // önceki servis bootout edildi ve plist'i ezildi: geri yüklenmez, servis kurulu değil (yeniden `vlad hunter install`)
          throw new Error(`launchctl bootstrap başarısız (${b.code}, ${HUNTER_LABEL}): ${b.stderr.trim() || b.stdout.trim()}; plist kaldırıldı, watch servisi kurulu değil`);
        }
        steps.push(`plist yazıldı: ${plist}`, `launchctl bootstrap ${HUNTER_LABEL}`);
      } finally {
        rmSync(tmp, { recursive: true, force: true });
      }
      return steps;
    },
    async uninstall() {
      guard();
      const b = await lc(["bootout", `${target}/${HUNTER_LABEL}`]);
      if (b.code !== 0 && !notLoaded(b)) throw new Error(`launchctl bootout başarısız (${b.code}, ${HUNTER_LABEL}): ${b.stderr.trim() || b.stdout.trim()}; plist silinmedi`);
      const steps = [`launchctl bootout ${HUNTER_LABEL}`];
      if (existsSync(plist)) { rmSync(plist, { force: true }); steps.push(`plist silindi: ${plist}`); }
      steps.push("hunter ikilisi ve dizin yerinde kaldı");
      return steps;
    },
    async status() {
      const bin = isExec(hunterBin) ? hunterBin : null;
      let watch: unknown = null;
      if (bin && (o.run || !inTestEnv())) { // salt okuma; yine de testte gerçek ikili çalıştırılmaz
        try {
          const s = await run(bin, ["stats", "--json"], HUNTER_STEP_TIMEOUT_MS.short);
          if (s.code === 0) watch = (JSON.parse(s.stdout) as { watch?: unknown }).watch ?? null;
        } catch { watch = null; }
      }
      if (!existsSync(plist)) return { installed: false, running: false, detail: "plist yok (vlad hunter install ile kurulur)", bin, watch };
      const r = await lc(["print", `${target}/${HUNTER_LABEL}`]);
      const running = r.code === 0 && /state = running/.test(r.stdout);
      return { installed: true, running, detail: r.code === 0 ? (running ? "çalışıyor" : "yüklü, çalışmıyor") : "plist var, launchd'de yüklü değil", bin, watch };
    },
  };
}
