import { userInfo } from "node:os";
import { join, resolve } from "node:path";
import type { Command } from "commander";
import { loadConfig } from "../../kb/index.js";
import { getVladHome } from "../../kb/home.js";
import type { Kit } from "../kit.js";
import type { Opts } from "../ctx.js";
import { assertNotWorker } from "../../mode/guard.js";
import { requireTtyOrApprovedOp } from "../../mode/token.js";
import type { HunterInstaller } from "../../history/launchd.js";

/**
 * hunter canlı dizin servisi CLI'ı (T20261128-09). `hunter install|uninstall`: cargo kurulumu + launchd `dev.hunter.watch`
 * (TTY ya da telefon onayı; `memwatch install` deseni); `hunter status`: salt okuma. Test enjeksiyonu yalnız `registerHunter(…, deps)` ile.
 */
export interface HunterCliDeps {
  installer?: HunterInstaller;
  platform?: NodeJS.Platform;
  isTTY?: () => boolean;
  /** hunter reposu (varsayılan: vlad.config.json `hunterRepo` ?? `~/dev/hunter`). */
  repo?: string;
}

/** `hunterRepo`: mutlak, `~/` ile ya da VLAD_HOME'a göre göreli; yoksa passwd ev dizinindeki `dev/hunter`. */
function defaultRepo(): string {
  const home = userInfo().homedir;
  let p: string | undefined;
  try { p = loadConfig().hunterRepo; } catch { /* bozuk config: varsayılan */ }
  if (!p) return join(home, "dev", "hunter");
  return resolve(getVladHome(), p === "~" ? home : p.startsWith("~/") ? join(home, p.slice(2)) : p);
}

type WatchInfo = { running?: boolean; pid?: number; lag_ms?: number; last_error?: string | null } | null;

export function registerHunter(program: Command, k: Kit, deps: HunterCliDeps = {}): void {
  const { def, out } = k;
  const platform = (): NodeJS.Platform => deps.platform ?? process.platform;
  const installer = async (): Promise<HunterInstaller> => deps.installer ?? (await import("../../history/launchd.js")).createHunterInstaller();
  const guardPrivileged = (what: string): void => {
    assertNotWorker();
    if (platform() !== "darwin") throw new Error(`hunter ${what} yalnız macOS'ta çalışır`);
    const tty = (deps.isTTY ?? (() => process.stdin.isTTY === true))();
    try { requireTtyOrApprovedOp(tty); } catch (e) {
      throw new Error((e as Error).message.startsWith("yalnız etkileşimli") ? `hunter ${what} ${(e as Error).message}` : (e as Error).message);
    }
  };

  const hu = program.command("hunter").description("hunter canlı dizin servisi (cargo kurulumu + launchd dev.hunter.watch; yalnız macOS)");

  def(hu, "install", "hunter'ı cargo ile kurar, dizin yoksa ilk dizini kurar, watch'ı launchd'ye kurar (terminalde ya da telefon onayıyla)", async (o: Opts) => {
    guardPrivileged("install");
    const steps = await (await installer()).install({ repo: deps.repo ?? defaultRepo() });
    out(o, { installed: true, steps }, ["hunter servisi kuruldu:", ...steps.map((s) => `  ${s}`)].join("\n"));
  });
  def(hu, "uninstall", "hunter watch servisini launchd'den kaldırır; ikili ve dizin kalır (terminalde ya da telefon onayıyla)", async (o: Opts) => {
    guardPrivileged("uninstall");
    const steps = await (await installer()).uninstall();
    out(o, { uninstalled: true, steps }, ["hunter servisi kaldırıldı:", ...steps.map((s) => `  ${s}`)].join("\n"));
  });
  def(hu, "status", "hunter watch servis durumu ve dizin watch alanı (salt okuma)", async (o: Opts) => {
    let service: Awaited<ReturnType<HunterInstaller["status"]>> | null = null;
    try { service = platform() === "darwin" ? await (await installer()).status() : null; } catch { service = null; }
    const w = (service?.watch ?? null) as WatchInfo;
    const lines = [
      `servis: ${service ? (service.installed ? service.detail : "kurulu değil") : "bilinmiyor"}`,
      `ikili: ${service?.bin ?? "bulunamadı"}`,
      w ? `watch: ${w.running ? "çalışıyor" : "durmuş"} (pid ${w.pid ?? "-"}, gecikme ${w.lag_ms ?? "-"} ms)${w.last_error ? `, son hata: ${w.last_error}` : ""}` : "watch: bilgi yok (dizin yok ya da watch hiç çalışmadı)",
    ];
    out(o, { service: service ? { installed: service.installed, running: service.running, detail: service.detail, bin: service.bin } : null, watch: w }, lines.join("\n"));
  });
}
