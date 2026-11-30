import { execFileSync } from "node:child_process";

/** PreToolUse(Bash) hook: yalnız çalışan oturumlarda (VLAD_TASK_ID ya da cwd `vlad/T…` dalı) `git push` argv'sini doğrular; ret = çıkış 2 + stderr. Fail-closed: hata/yükleme hatasında ham girdi `git … push` içeriyorsa çıkış 2. */
function ownId(cwd: string): string | null {
  const env = process.env.VLAD_TASK_ID;
  if (env && /^T\d{8}-\d+$/.test(env)) return env;
  try {
    const b = execFileSync("git", ["symbolic-ref", "--short", "HEAD"], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"], timeout: 5000 }).trim();
    return /^vlad\/(T\d{8}-\d+)$/.exec(b)?.[1] ?? null;
  } catch { return null; }
}
const block = (msg: string) => { process.stderr.write(msg + "\n"); process.exitCode = 2; };
// catch yolunda import kullanılamaz: <repo>-wt/T… dizini satır içi kalıpla tanınır (F-vlad-287)
const WT_DIR = /[\\/][^\\/]*-wt[\\/]T\d{8}-\d+(?:[\\/]|$)/i;
const mentionsPush = (raw: string) => /\bgit\b[\s\S]*\bpush\b/i.test(raw); // F-vlad-405: büyük/küçük harf duyarsız (checkWorkerPush ile aynı)

let raw = "";
process.stdin.setEncoding("utf8");
process.stdin.on("data", (d) => (raw += d));
process.stdin.on("end", async () => {
  try {
    const { checkWorkerPush, MAX_WORKER_CMD, CMD_TOO_LONG } = await import("./push-guard.js");
    const { checkWorkerMode, MODE_GUARD_TOOLS } = await import("./mode-guard.js");
    const j = JSON.parse(raw);
    const tool = j?.tool_name;
    if (typeof tool !== "string" || !MODE_GUARD_TOOLS.includes(tool)) return;
    const cwd = typeof j.cwd === "string" ? j.cwd : process.cwd();
    const id = ownId(cwd);
    // F-vlad-287: çalışan = VLAD_TASK_ID (hook, Claude sürecinin ortamını miras alır; komuttaki `env -u` ona dokunmaz) ya da vlad/T… dalı ya da <repo>-wt/T… dizini
    const worker = id !== null || !!process.env.VLAD_TASK_ID?.trim() || (await import("../mode/guard.js")).inWorkerWorktreeDir(cwd);
    if (!worker) return; // ana VLAD / kullanıcı oturumu
    const rawCmd = j?.tool_input?.command;
    if (tool === "Bash" && typeof rawCmd === "string" && rawCmd.length > MAX_WORKER_CMD) return block(CMD_TOO_LONG); // ayrıştırmadan ret (hem push-guard hem mode-guard için)
    let kb: string | null = null, home: string | null = null;
    try { const h = await import("../kb/home.js"); home = h.getVladHome(); kb = h.resolveKbDir(home).dir; } catch { /* kb çözülemedi: mode.json yazımı fail-closed */ }
    const modeWhy = checkWorkerMode(tool, j.tool_input, kb, { vladHome: home, cwd });
    if (modeWhy) return block(modeWhy);
    const cmd = j?.tool_input?.command;
    if (tool !== "Bash" || typeof cmd !== "string" || (id === null && !process.env.VLAD_TASK_ID)) return; // push doğrulaması önceki koşulla aynı
    const why = checkWorkerPush(cmd, id);
    if (why) block(why);
  } catch (e) {
    const asWorker = !!process.env.VLAD_TASK_ID || ownId(process.cwd()) !== null || WT_DIR.test(process.cwd());
    // okuma/yazma araçları: hata halinde koşulsuz ret (bozuk JSON'da tool_name regex ile okunur); sadece çalışan oturumunda
    if (asWorker && /"tool_name"\s*:\s*"(?:Read|Grep|Glob|NotebookEdit|Edit|Write|MultiEdit)"/.test(raw)) return block(`mod-koruma hatası (fail-closed): ${e instanceof Error ? e.message : String(e)}`);
    // K1: APFS ad eşdeğerleri (mode-guard.ts fold ile aynı tablo; catch yolunda import yok) kelime denetiminden önce katlanır
    const folded = raw.replace(/[ſKßẞﬀ-ﬆ]/g, (c) => ({ "ſ": "s", "K": "k", "ß": "ss", "ẞ": "ss", "ﬀ": "ff", "ﬁ": "fi", "ﬂ": "fl", "ﬃ": "ffi", "ﬄ": "ffl", "ﬅ": "st", "ﬆ": "st" })[c]!);
    if (mentionsPush(raw) || (/mode|settings|vlad\.config|dist.hooks|vlad-secret/i.test(folded) && (process.env.VLAD_TASK_ID || ownId(process.cwd()) || WT_DIR.test(process.cwd())))) block(`push-guard hatası (fail-closed): ${e instanceof Error ? e.message : String(e)}`);
  }
});
