import type { Command } from "commander";
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { brainRepoPath, gateMachineOf } from "../../machines/remote.js";
import { join } from "node:path";
import { gateWaiting, gateWaitingText } from "../../tasks/gate-wait.js";
import { kbPaths } from "../../kb/home.js";
import { readDoc } from "../../kb/index.js";
import type { ProjectCard } from "../../kb/index.js";
import type { RemoteStallPlan } from "../../tasks/liveness.js";
import { lintAgeNote, refreshLintCacheIfStale } from "../../audit/lint-cache.js";
import { workerState } from "../../agent/forward.js";
import { addressWarning } from "../../agent/addr-check.js";
import { selfName } from "../../fleet/state.js";
import { loadConfig } from "../../kb/index.js";
import { readNow } from "../../kb/test-clock.js"; // VLAD_TEST_NOW: vlad-read eşlik testi (T20261128-20)
import { staleSummaryText, undigestedNote } from "../../projects/status.js";
import { listTasks, statusSummary } from "../../tasks/index.js";
import { diskWarning, type DiskWarning } from "../../tasks/cleanup-merged.js";
import { emulatorWarning, type EmulatorWarning } from "../../tasks/emulators.js";
import type { Kit } from "../kit.js";
import type { Opts } from "../ctx.js";
import { approverServiceWarning } from "../../approver/health.js";
import { countNotices, defaultNotifyDir, listNotices } from "../../monitor/notify.js";
import { uncommittedTaskIds } from "../../tasks/worker-dirty.js";

/** F-vlad-368: config'teki kendi Agent adresi bu makinede yoksa (DHCP) uyarı metni; okunamazsa sessizce null. */
function agentAddressNote(): string | null {
  try {
    const cfg = loadConfig();
    return cfg.machines ? addressWarning(cfg, selfName()) : null;
  } catch { return null; }
}

/** K6: son kapıda bekleyen makine gate'leri (yalnız --summary metni; JSON şekli değişmez). Ağ yok; okunamazsa sessizce boş. */
function gateWaitNote(): string {
  try {
    const cards = new Map<string, string[]>();
    const machinesOf = (slug: string): string[] => {
      if (!cards.has(slug)) {
        const f = join(kbPaths().projects, `${slug}.md`);
        cards.set(slug, existsSync(f) ? readDoc<ProjectCard>(f).data.machines ?? [] : []);
      }
      return cards.get(slug)!;
    };
    const cfg = loadConfig();
    const tasks = listTasks({ state: ["awaiting_approval"] }).filter((t) => t.data.kind === "pipeline" && !t.data.parent);
    const byId = new Map(tasks.map((t) => [t.data.id, t]));
    let self: string | null = null;
    try { self = selfName(); } catch { /* kimlik belirsiz: pin yoksa not basılmaz */ }
    const pin = (id: string): string | null => (cfg.machines ? gateMachineOf(byId.get(id)!, cfg) : null);
    const waiting = tasks.map((t) => ({ id: t.data.id, project: t.data.project, parent: t.data.parent ?? null, state: t.data.state, kind: t.data.kind, body: t.body }));
    return gateWaitingText(gateWaiting(waiting, {
      machinesOf,
      ranOn: (t) => pin(t.id) ?? self, // close.ts: gate'i koşan makine = uzak pin ?? self
      headOf: (t) => { // gate'lenecek commit: çatı dalının yerel head'i; uzak pinli çatıda yerel dal bayat olabilir → bağlama yok
        if (pin(t.id)) return null;
        const r = spawnSync("git", ["-C", brainRepoPath(t.project, cfg), "rev-parse", "--verify", "-q", `refs/heads/vlad/${t.id}`], { encoding: "utf8", timeout: 5_000 });
        const sha = (r.stdout ?? "").trim();
        return r.status === 0 && /^[0-9a-f]{40}$/.test(sha) ? sha : null;
      },
    }));
  } catch { return ""; }
}

/** F-vlad-375: low free disk on the worktree volume; a failing probe must never take status (or the SessionStart hook) down. The hook only reads the free space (no git scan). */
function safeDiskWarning(hook: boolean): DiskWarning | null {
  try { return diskWarning(loadConfig(), { scan: !hook }); } catch { return null; }
}

/** F-vlad-384: emulators open for hours with no active task; only reports, never closes. A failing probe must never take status down. */
function safeEmulatorWarning(activeIds: string[]): EmulatorWarning | null {
  try { return emulatorWarning(new Set(activeIds)); } catch { return null; }
}

/** Monitor bildirim kuyruğu özeti; okunamazsa sessizce 0 (açılış özetini asla düşürme). */
function monitorNotices(): { count: number; items: { task: string; kind: string }[]; uncommitted: number } {
  try {
    const dir = defaultNotifyDir();
    const count = countNotices(dir);
    // F-vlad-357: monitor pull commits nothing; remind VLAD when notice tasks are still uncommitted in the kb
    const uncommitted = count ? uncommittedTaskIds(listNotices(dir, { limit: 200 }).map((x) => x.task)).length : 0;
    return { count, items: listNotices(dir, { limit: 3 }).map((x) => ({ task: x.task, kind: x.kind })), uncommitted };
  } catch { return { count: 0, items: [], uncommitted: 0 }; }
}

export function registerStatus(program: Command, k: Kit): void {
  const { ctx, out, def, statusLine, withModel } = k;
  def(program, "status", "Aktif görevler; eski running görevleri stalled yapar", (o: Opts) => {
    // SessionStart hook: refresh a stale lint cache first (short timeout); a refresh that did not finish shows the old numbers as "eski"
    const lintStale = o.hook && o.summary && o.mark !== false ? refreshLintCacheIfStale({ canRun: () => ["brain", "off"].includes(workerState().kind) }).stale : false;
    // VLAD_TEST_NOW yalnız yan etkisiz okumada: sızan değişken işaretlemeyi (markStale/expireMode) sahte saatle yazdıramaz
    const s = statusSummary(loadConfig(), o.mark === false ? readNow() : new Date(), undefined, undefined, { mark: o.mark !== false, remotePlans: o.remotePlans as RemoteStallPlan[] | undefined });
    const disk = safeDiskWarning(!!o.hook); // F-vlad-375
    const emu = safeEmulatorWarning(s.active.map((t) => t.data.id)); // F-vlad-384
    if (o.summary) {
      const mn = monitorNotices();
      const approverWarn = approverServiceWarning(); // F-vlad-355: servis sessizce kalkarsa SessionStart'ta görünür
      const addrWarn = agentAddressNote(); // F-vlad-368
      // "rapor" covers inbox records and closing reports of done tasks that /digest has not processed
      const gateWait = s.counts.awaiting_approval ? gateWaitNote() : "";
      const line =
        `İşlenmemiş ${s.inbox + s.undigested} rapor, ${s.active.length} aktif görev ` +
        `(${s.counts.awaiting_approval} onay bekliyor, ${s.counts.stalled} takıldı, ${s.counts.blocked} soru soruyor, ${s.failed.length} hatalı)` +
        (gateWait ? `, ${gateWait}` : "") +
        (s.undigested ? `, ${undigestedNote(s.undigested, s.oldestUndigested)}` : "") +
        (s.staleSummaries.length ? `, ${s.staleSummaries.length} bayat/eksik proje özeti: ${staleSummaryText(s.staleSummaries)}` : "") +
        (s.pendingDigest ? `, ${s.pendingDigest} onay bekleyen digest maddesi` : "") +
        (s.openSevereFindings ? `, ${s.openSevereFindings} açık kritik/yüksek bulgu` : "") +
        (s.kbLint.count ? `, ${s.kbLint.count} kb çelişkisi${lintStale ? " (lint önbelleği eski)" : lintAgeNote(s.kbLint)}` : lintStale ? ", kb lint önbelleği eski" : "") +
        (mn.count ? `, ${mn.count} monitor bildirimi (${mn.items.map((x) => x.task).join(", ")}${mn.count > mn.items.length ? ", …" : ""})` : "") +
        (mn.uncommitted ? `, ${mn.uncommitted} monitor görevi kb'de commit bekliyor (vlad kb commit --push)` : "") +
        (s.kbDirty ? `; UYARI: ${s.kbDirty.message}` : "") +
        (approverWarn ? `; UYARI: ${approverWarn}` : "") +
        (addrWarn ? `; UYARI: ${addrWarn}` : "") +
        (disk ? `; UYARI: ${disk.text}` : "") +
        (emu ? `; UYARI: ${emu.text}` : "") +
        (s.mode ? `; ${s.mode}` : "");
      if (o.hook) {
        // SessionStart hook JSON: systemMessage kullanıcıya görünür, additionalContext modelin bağlamına girer.
        ctx.stdout.write(JSON.stringify({
          systemMessage: `VLAD: ${line}`,
          hookSpecificOutput: { hookEventName: "SessionStart", additionalContext: line },
        }) + "\n");
        return;
      }
      out(o, { ...s, ...(mn.count ? { monitorNotices: mn } : {}), ...(disk ? { diskWarning: disk } : {}), ...(emu ? { emulatorWarning: emu } : {}), active: s.active.map((t) => t.data), failed: s.failed.map((t) => t.data), summary: line }, line);
      return;
    }
    const lines = [...s.active.map(statusLine), `inbox: ${s.inbox}`];
    if (s.mode) lines.push(`mod: ${s.mode}`);
    if (s.kbDirty) lines.push(`UYARI: ${s.kbDirty.message}`);
    const addrWarn = agentAddressNote();
    if (addrWarn) lines.push(`UYARI: ${addrWarn}`);
    if (disk) lines.push(`UYARI: ${disk.text}`);
    if (emu) lines.push(`UYARI: ${emu.text}`);
    if (s.newlyStalled.length) lines.push(`takıldı: ${s.newlyStalled.join(", ")}`);
    if (s.failed.length) lines.push(`hatalı: ${s.failed.map((t) => t.data.id).join(", ")}`);
    out(o, { ...s, ...(disk ? { diskWarning: disk } : {}), ...(emu ? { emulatorWarning: emu } : {}), active: s.active.map((t) => withModel(t)), failed: s.failed.map((t) => t.data) }, lines.join("\n"));
  }).option("--summary", "tek satır özet")
    .option("--no-mark", "yan etkisiz okuma: stalled işaretleme ve mod penceresi temizliği yapılmaz (aynı JSON şekli)")
    .option("--hook", "--summary ile: SessionStart hook JSON'u (systemMessage + additionalContext)");
}
