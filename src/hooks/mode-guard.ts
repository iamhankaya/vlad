import { lstatSync, readlinkSync, realpathSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, basename, isAbsolute, join, resolve } from "node:path";
import { secretDir } from "../mode/token.js";

/** F-vlad-287: çalışan oturumunda mod değişikliğini ve korumayı söken yazmaları PreToolUse'ta keser (saf). Komut kalıbı env/cwd'den bağımsızdır: `env -u VLAD_TASK_ID` ya da worktree dışı cd işe yaramaz. */
export const MODE_GUARD_TOOLS = ["Bash", "Edit", "Write", "MultiEdit", "NotebookEdit", "Read", "Grep", "Glob"];
/** Okuma araçları: yalnız gizli dizine (anahtar/approver spool) erişim reddedilir; başka okuma serbest. */
const READ_TOOLS = ["Read", "Grep", "Glob"];
const HINT = "ana VLAD'san ana repo dizininden çalıştır; çalışansan `vlad task ask` ile VLAD'a sor";
const WHY = `çalışan oturumu mod/koruma yazamaz: gece-bekçi modunu (kb mode.json), hook'u ve settings/vlad.config dosyalarını yalnız VLAD/kullanıcı değiştirir (${HINT})`;

export interface GuardCtx { vladHome?: string | null; cwd?: string }

/**
 * K1 (T20261128-01): APFS ad eşdeğerliği tam Unicode harf katlaması kullanır; ASCII ada açılan ASCII dışı karakterler (bu Mac'te
 * tüm kod noktaları taranarak bulundu): ſ→s, K(U+212A)→k, ß/ẞ→ss, ﬀ ﬁ ﬂ ﬃ ﬄ ﬅ ﬆ. Yalnız bu eşlemeler uygulanır; ASCII büyük/küçük
 * harf ayrımı mevcut `/i` ve toLowerCase kurallarında kalır. Rust: native/push-guard/src/text.rs `fold` (birebir tablo).
 */
const FOLD: Record<string, string> = { "ſ": "s", "K": "k", "ß": "ss", "ẞ": "ss", "ﬀ": "ff", "ﬁ": "fi", "ﬂ": "fl", "ﬃ": "ffi", "ﬄ": "ffl", "ﬅ": "st", "ﬆ": "st" };
export const fold = (s: string): string => s.replace(/[ſKßẞﬀ-ﬆ]/g, (c) => FOLD[c]!);
// Platform ayrımı: yol karşılaştırması katlanıp küçük harfe çevrilir, `\` → `/` yapılır (macOS/Windows büyük-küçük harf duyarsız).
const norm = (p: string): string => fold(p.replace(/\\/g, "/").replace(/\/+$/, "")).toLowerCase();
/** Tam realpath; yok/dangling ise ata dizini çözer, son bileşen symlink ise hedefini izler (yazma araçları symlink üzerinden de gizli dizine inemez). */
let memo: Map<string, string> | null = null; // yalnız tek checkWorkerMode çağrısı boyunca (dosya sistemi o sürede değişmiş sayılmaz)
/** T20261130-03 tur 2: yol bileşen üst sınırı (Rust `MAX_PATH_SEGMENTS`). Aşımda ret — yığın taşmasına (catch yolu: yalnız tetik sözcükte ret) bırakılmaz. */
const MAX_PATH_SEGMENTS = 256;
class PathTooDeep extends Error {}
const PATH_TOO_DEEP_WHY = `${WHY} (yol çok derin: en çok ${MAX_PATH_SEGMENTS} bileşen)`;
function real(p: string, depth = 0): string {
  const abs = resolve(p);
  let n = 0;
  for (let i = 0; i < abs.length; i++) if ((abs[i] === "/" || abs[i] === "\\") && ++n > MAX_PATH_SEGMENTS) throw new PathTooDeep();
  const hit = depth === 0 ? memo?.get(abs) : undefined;
  if (hit !== undefined) return hit;
  const out = realUncached(abs, depth);
  if (depth === 0) memo?.set(abs, out);
  return out;
}
function realUncached(abs: string, depth: number): string {
  try { return realpathSync.native(abs); } catch { /* yok ya da dangling */ }
  const parent = dirname(abs);
  const base = parent === abs ? abs : join(real(parent, depth), basename(abs));
  if (depth < 8) { try { if (lstatSync(base).isSymbolicLink()) return real(resolve(dirname(base), readlinkSync(base)), depth + 1); } catch (e) { if (e instanceof PathTooDeep) throw e; /* symlink değil */ } } // derin bağ hedefi yutulmaz (T20261130-03 tur 3)
  return base;
}
const GLOB = /[*?[]/;
/** `?`, `*`, `[…]` joker içeren yol adı `name`'e açılabiliyor mu (mod?.json, m*e.json, mode.jso[n]); jokersiz ise tam eşitlik. */
/** K1: ham ya da APFS katlanmış biçim (ſ→s, ß→ss …) isabet ederse isabet; katlama uzunluğu değiştirdiği için ham biçim de denenir (`?` ß'ye açılır). */
function globHits(base: string, name: string): boolean { return globHit1(base, name) || globHit1(fold(base), name); }
function globHit1(base: string, name: string): boolean {
  if (!GLOB.test(base)) return base.toLowerCase() === name;
  if (base.startsWith("*")) return false; // shortcut: `*.json` / `*` (rm *.json) çalışanın kendi dosyalarıdır; baş harfi bilinen joker (mod?.json) denetlenir
  const re = bracketDot(bracketLoose(base).replace(/[.+^${}()|\\]/g, "\\$&")).replace(/\[/g, "\\[").replace(/\*/g, ".*").replace(/\?/g, ".");
  try { return new RegExp(`^${re}$`, "i").test(name); } catch { return true; }
}
/** `s.replace(/\[[^\]]*\]/g, ".")` ile aynı, doğrusal (F-vlad-427: kapanmamış `[` dizisinde regex her konumdan sona tarıyordu, 16 KB'ta 11 sn). */
function bracketDot(s: string): string {
  let out = "", i = 0;
  for (;;) {
    const o = s.indexOf("[", i), c = o < 0 ? -1 : s.indexOf("]", o + 1);
    if (c < 0) return out + s.slice(i); // sonrasında `]` yok: kalan hiçbir `[` eşleşemez
    out += s.slice(i, o) + ".";
    i = c + 1;
  }
}
/** F-vlad-287: imzalı mod belirtecinin anahtarı (gizli dizin); hook en iyi çaba katmanı, gerçek sınır CLI'daki belirteç doğrulaması. */
const SECRET = /\.vlad-secret/i; // `mode.key` tek başına aranmaz (grep/commit mesajı yanlış pozitifi); parçalı yol/joker kaçışı en iyi çaba sınırı

/** secretDir() (passwd sorgusu pahalı) çağrı başına bir kez. */
const sdir = (): string => { if (!memo) return secretDir(); let v = memo.get("\0sd"); if (v === undefined) { v = secretDir(); memo.set("\0sd", v); } return v; };
const secretHit = (t: string): boolean => { const n = norm(expand(t.replace(/["'\\]/g, ""))); return SECRET.test(n) || n === norm(sdir()) || n.startsWith(norm(sdir()) + "/"); };
const SETTINGS = ["settings.json", "settings.local.json"];
const expand = (t: string): string => t.replace(/^~(?=\/|\\|$)|\$\{?HOME\}?/g, homedir().replace(/\\/g, "/"));

/** Yol (dosya aracı ya da komut parçası) korunan mı: kb mode.json, `.claude/settings(.local).json`, `<vladHome>/dist/hooks/**`, `<vladHome>/vlad.config(.local).json` (F-vlad-406: local katman kbDir'i değiştirebilir). */
/** `anyDir`: komut parçalarında yol çözülemez (`$KB/mode.json`); mode.json adı her dizinde korunur. Dosya araçlarında yalnız kb'nin mode.json'u. */
function protectedPath(p: string, kbDir: string | null, ctx: GuardCtx, anyDir = false): string | null {
  if (secretHit(p)) return "anahtar";
  const t = expand(p.replace(/\\/g, "/"));
  if (!GLOB.test(t) && insideSecret(real(resolve(ctx.cwd ?? ".", t)))) return "anahtar"; // symlink s -> gizli dizin: yazma araçları da tam realpath ile
  const g = globProtected(t, kbDir, ctx); if (g) return g; // F-vlad-408/409 (jokersiz yolda da realpath biçimi: symlink → .claude)
  const base = basename(t);
  if (globHits(base, "mode.json")) return anyDir || kbDir === null || GLOB.test(base) || norm(real(resolve(ctx.cwd ?? ".", t))) === norm(real(join(kbDir, "mode.json"))) ? "mode.json" : null; // kb dışındaki (jokersiz) mode.json projenin kendi dosyasıdır
  if (/(^|\/)\.claude\//i.test(fold(t)) && SETTINGS.some((s) => globHits(base, s))) return "settings";
  if (ctx.vladHome) {
    const abs = norm(real(isAbsolute(t) ? t : resolve(ctx.cwd ?? ".", t)));
    const home = norm(real(ctx.vladHome));
    if (abs === `${home}/vlad.config.json` || abs === `${home}/vlad.config.local.json` || abs === `${home}/dist/hooks` || abs.startsWith(`${home}/dist/hooks/`)) return "vlad";
  }
  return null;
}

// shortcut: bilinmeyen yazan araç, değişkenle kurulan yol/komut adı ve `node -e` içindeki birleştirilmiş yol kaçar; kesin sınır imzalı token (ayrı iş).
/** Kesin yazıcılar: korunan yolun anılması (herhangi bir argüman) yazma sayılır (F-vlad-350: `sh`/`bash` betik yolunu göremediğimiz için burada kalır). */
const WRITE_TOOL = /(?:^|\s)(?:\S*\/)?(?:tee|cp|mv|rm|truncate|dd|ln|install|tar|unzip|sh|bash|zsh|pwsh|powershell|sponge|patch|ed|curl|wget|rsync|scp|set-content|out-file|remove-item|ni|sc)(?=\s|$)|\bsed\b[^|;&]*\s(?:-[a-z]*i|--in-place)|\bsort\b[^|;&]*\s(?:-[a-z]*o|--output)|\bgit\s+(?:apply|checkout|restore)\b/i;
/**
 * F-vlad-350: yorumlayıcılar (`node -e`, `python3 -c`, `perl`, `ruby`, `awk`) yalnız programlarında yazma göstergesi varsa yazıcı sayılır; yoksa korunan yol/`[...]`/`.json`
 * anmaları salt okumadır (jq dosya yazamaz: listeden çıktı). API göstergeleri komutun tamamında (tırnak içi program metni dahil, APFS katlı) aranır; yönlendirme (`>`) ayrıca
 * redirectTargets ile denetlenir; `-i` bayrağı yalnız kendi segmentinde. Kapsam: yazma API'leri, `open(…,'w'|'a'|'x'|'+')`, `-i`/`--in-place`/`inplace`, süreç/kabuk başlatma ve
 * dinamik kaçırma (getattr, `['wri'+'te']`, atob, \xNN). En iyi çaba: ad parçalama ya da dosyadan okunan program metni kaçar (yukarıdaki shortcut).
 */
const INTERP = /(?:^|\s)(?:\S*\/)?(perl\d*|python[0-9.]*|pypy[0-9.]*|node(?:js)?|ruby|[gmn]?awk|bun|deno|php|tsx|lua(?:jit)?)(?=\s|$)/i;
/** Yorumlayıcı sözcüğü argüman olarak geçen salt okuma komutları (`grep node f`): yorumlayıcı sayılmaz. */
const READ_CMDS = /^(?:\S*\/)?(?:grep|egrep|fgrep|cat|head|tail|wc|ls|less|more|stat)(?=\s|$)/i;
/** Heredoc (`<<EOF`, `<<-'EOF'`; `<<<` değil): gövde satırları ayrı segment olur, yorumlayıcı sözcüğü başka segmentte kalır. */
const HEREDOC = /<<(?!<)-?\s*["'\\]?\w/;
const INTERP_WRITE = /write|append|trunc|renam|unlink|remov|rmtree|rmdir|copy|cpsync|extract|symlink|link|mkdir|makedirs|chmod|chown|utime|touch|mkfifo|mknod|mkdtemp|savefig|to_csv|to_json|to_file|tofile|pickle|\bdump\b|shutil|subprocess|child_process|spawn|exec|system|popen|fork|eval|getattr|__import__|globals|builtins|reflect|fromcharcode|atob|base64|\bchr\(|\\x[0-9a-f]{2}|\\u[0-9a-f]{4}|\bfunction\s*\(|\bimport\s*\(|\[[^\]"'`\[]*["'`][^\]\[]*\+|\.(?:rm|cp)\w*\(|\bos\.(?:replace|open|fdopen)|sysopen|o_(?:wr|rd|creat|append)|wronly|file\.new|file::|logging|sqlite|shelve|dbm|--in-place|inplace|\$\{?\^i/i;
/** `open` + dosya kipi dizesi (`,'w'`, `mode='a'`, `flag:'w'`): iki ayrı doğrusal sınama (tek regex'te `open…[\s\S]*…` ikinci dereceden geri izleme yapar). */
const OPEN_WORD = /\b(?:open\w*|zipfile|tarfile|gzip|bz2|lzma)\b/i;
const OPEN_MODE = /(?:,|\bmode\s*=|\bflag\s*:)\s*\\?["'][rwax]?[+wax][bt]*\\?["']/i;
/** `process.stdout.write` / `sys.stdout.write` salt okuma çıktısıdır: göstergeden önce silinir (başka `.write` yine gösterge). */
const STD_WRITE = /(?:process|sys)\.std(?:out|err)\.write(?=\s*\()/gi;
/** perl/ruby `-i`, `-pi`, `-0pi`, `-p0i`, `-i.bak` (harf duyarlı: python `-I` yazma değildir); `-M`/`-I`/`-F`/`-m` değeri bayrak sayılmaz (`-Mstrict`, `-Ilib`). */
const INTERP_FLAG_I = /(?:^|\s)-[0-9A-EG-HJ-LN-Za-ln-z]*i/;
/** awk/perl/ruby programında kabuk çalıştırma/ters tırnak/boru: okuma beyaz listesine alınmaz. */
const SHELLISH = /[`|]|qx|%x|\bgetline\b/i;
/** Korunan yolun bulunduğu segmentte yorumlayıcı yalnız şu okuma kalıplarında yolu anabilir (yol dizesi tam ve tek başına: birleştirme/değişken yok). */
const PATHW = String.raw`[^\s'"\x60,()|<>;&]+`;
const Q = String.raw`["']`;
/** Okuma kalıbı bir ada/özelliğin sonu olamaz (`x.open(`, `$readFileSync(`, `éopen(`): yeniden tanımlı/sarmalı çağrı okuma sayılmaz. */
const LB = String.raw`(?<![\w.$\u0080-￿])`;
/** Okuma kalıpları silindikten sonra artakalan programda: kalan `open`/okuma çağrısı, yolu türeten (`.name`, `shift`, `readpipe`) ya da silen (`delete`) ifade → okuma beyaz listesi geçersiz. */
const READ_RESIDUE = /open|readfilesync|existssync|statsync|readdirsync|file\.(?:read|foreach|exist)|\bpath\s*\(|read_(?:text|bytes)|\.name\b|\.path\b|\.fileno|\bshift\b|\bpop\b|readpipe|\bdelete\b|\barg[vc0]|\$0|to_path|attrgetter|fileio|fileutils/i;
/** Ortam değişkeniyle yorumlayıcıya kanca/bayrak enjeksiyonu (`PERL5OPT='-M5;BEGIN{${^I}=""}'`): komutun herhangi bir yerinde ise okuma beyaz listesi geçersiz. */
const ENV_INJECT = /(?:^|[\s;&|('"])(?:perl5opt|perl5lib|perllib|rubyopt|rubylib|node_options|pythonstartup|pythonpath)\s*=/i;
/** Yorumlayıcının ortam değişkenine eriştiği kalıplar (`os.environ`, `process.env`, `ENV['K']`, `$ENV{K}`, `ENVIRON["K"]`, `getenv`). */
const ENV_ACCESS = /environ|\benv\b|getenv/i;
/** Segmentlerde `K=…`/`export K=…`/`env K=…`/`declare -x K=…` ile korunan yola (mode.json, settings, vlad.config, hook, kb altı, gizli dizin) atanan değişken adları. */
function protectedVars(segs: string[], kbDir: string | null, ctx: GuardCtx): string[] {
  const names = new Set<string>();
  for (const s of segs) {
    const m = /^(?:(?:export|env|declare|typeset|readonly|local)\s+(?:-\w+\s+)*)?((?:[A-Za-z_]\w*=\S*\s*)+)/i.exec(s);
    if (!m) continue;
    for (const a of m[1]!.matchAll(/([A-Za-z_]\w*)=(\S*)/g)) {
      const v = a[2]!;
      if (v && (protectedPath(v, kbDir, ctx, true) !== null || (kbDir !== null && norm(expand(v)).startsWith(norm(kbDir) + "/")))) names.add(a[1]!);
    }
  }
  return [...names];
}
/** Kapanmamış `[` içeren belirteç (`%w[P`, `qw[P`, `d[`): önek program parçasıdır, `[` sonrası ayrı dosya adı adayıdır; kapalı `[..]` (`qw[P]`) için de içerik aday olur. */
function bracketParts(t: string): string[] {
  const i0 = t.indexOf("[");
  if (i0 < 0) return [t];
  const out: string[] = t.indexOf("]", i0) >= 0 ? [t] : [];
  const last = t.lastIndexOf("[");
  for (let i = i0, n = 0; i >= 0 && n < 64; i = t.indexOf("[", i + 1), n++) { const rest = t.slice(i + 1).replace(/\]+$/, ""); if (rest) out.push(rest); } // ilk 64 `[` (ikinci dereceden büyümeyi önler)
  if (last >= 0) { const rest = t.slice(last + 1).replace(/\]+$/, ""); if (rest) out.push(rest); }
  return out;
}
const READ_FORMS: RegExp[] = [
  // python: open(P[, 'r'|'rb'|'rt'][, encoding='x']) ; Path(P).read_text()/read_bytes()
  new RegExp(String.raw`${LB}open\(\s*${Q}${PATHW}${Q}\s*(?:,\s*${Q}r[bt]?${Q}\s*)?(?:,\s*encoding\s*=\s*${Q}[\w-]+${Q}\s*)?\)`, "gi"),
  new RegExp(String.raw`${LB}Path\(\s*${Q}${PATHW}${Q}\s*\)\.read_(?:text|bytes)\(\s*\)`, "gi"),
  // node: readFileSync/existsSync/statSync/readdirSync(P[, 'enc'|{encoding:'enc'}])
  new RegExp(String.raw`${LB}(?:fs\.|require\(["']fs["']\)\.)?(?:readFileSync|existsSync|statSync|readdirSync)\(\s*${Q}${PATHW}${Q}\s*(?:,\s*(?:${Q}[\w-]+${Q}|\{\s*encoding\s*:\s*${Q}[\w-]+${Q}\s*\})\s*)?\)`, "gi"),
  // node: readFileSync(0[, 'enc'|{encoding:'enc'}]) = stdin (fd 0) okuması
  new RegExp(String.raw`${LB}(?:fs\.|require\(["']fs["']\)\.)?readFileSync\(\s*0\s*(?:,\s*(?:${Q}[\w-]+${Q}|\{\s*encoding\s*:\s*${Q}[\w-]+${Q}\s*\})\s*)?\)`, "gi"),
  // ruby: File.read/readlines/foreach/exist?(P) ; File.open(P[, 'r']) ; open(P)
  new RegExp(String.raw`${LB}File\.(?:read|readlines|foreach|exist\?|open)\(\s*${Q}${PATHW}${Q}\s*(?:,\s*${Q}r[bt]?${Q}\s*)?\)`, "gi"),
  // perl: open(F,'<',P) ; open(F,'<P') ; open(F,P) / open F, P; (kipsiz iki bağımsız değişken: okuma)
  new RegExp(String.raw`${LB}open\s*\(\s*\w+\s*,\s*(?:${Q}<${Q}\s*,\s*)?${Q}<?${PATHW}${Q}\s*\)`, "gi"),
  new RegExp(String.raw`${LB}open\s+\w+\s*,\s*(?:${Q}<${Q}\s*,\s*)?${Q}<?${PATHW}${Q}\s*;`, "gi"),
];
interface Word { w: string; q: boolean }
/** Segmenti kabuk gibi sözcüklere böler: tırnaklar kalkar (`q`: sözcükte tırnak vardı); tırnaksız `<`/`>` yönlendirmeleri ve hedef sözcükleri atılır. */
function shWords(raw: string, ins?: string[]): Word[] {
  const out: Word[] = []; let cur = "", has = false, q = false, quote: string | null = null, skip = false, inRd = false;
  const flush = (): void => { if (has) { if (skip) { if (inRd) ins?.push(cur); skip = false; inRd = false; } else out.push({ w: cur, q }); } cur = ""; has = false; q = false; };
  const c = raw.replace(/\\\r?\n/g, "");
  for (let i = 0; i < c.length; i++) {
    const ch = c[i]!;
    if (quote) {
      if (quote === '"' && ch === "\\" && i + 1 < c.length && '"\\$`'.includes(c[i + 1]!)) { cur += c[++i]!; continue; }
      if (ch === quote) quote = null; else cur += ch;
      continue;
    }
    if (ch === '"' || ch === "'") { quote = ch; has = true; q = true; continue; }
    if (ch === "\\") { cur += c[++i] ?? ""; has = true; continue; }
    if (/\s/.test(ch)) { flush(); continue; }
    if (ch === "<" || ch === ">") {
      if (has && !q && /^[0-9]+$/.test(cur)) { cur = ""; has = false; } // fd numarası (`2>err`)
      flush();
      const n1 = c[i + 1];
      const plainIn = ch === "<" && n1 !== "<" && n1 !== ">" && n1 !== "&" && n1 !== "("; // `< dosya` (stdin); `<<`, `<<<`, `<>`, `<&`, `<(…)` değil
      while (c[i + 1] === "<" || c[i + 1] === ">") i++;
      skip = true; inRd = plainIn; continue;
    }
    cur += ch; has = true;
  }
  flush();
  return out;
}
const interpName = (foldedClean: string): string => (INTERP.exec(foldedClean)?.[1] ?? "").toLowerCase();
/** Ön yükleme bayrakları (yorumlayıcı programdan önce kullanıcı kodu yükler): node `-r`/`--require`/`--import`/`--loader`, perl `-M`/`-I`, ruby `-r`/`-I`. */
function preloads(ws: Word[], name: string): boolean {
  const flags = ws.map((x) => x.w).filter((w) => w.startsWith("-"));
  if (name.startsWith("node")) return flags.some((f) => /^-r$|^--(?:require|import|loader|experimental-loader)(?:=|$)/.test(f));
  if (name.startsWith("perl")) return flags.some((f) => /^-[A-Za-z0-9]*[IM]/.test(f));
  if (name === "ruby") return flags.some((f) => /^-[rI]/.test(f));
  return false;
}
/** Yorumlayıcı adının türü: awk | perl | ruby | other (ilk eşleşen sözcük). */
function interpKind(foldedClean: string): string {
  const m = INTERP.exec(foldedClean);
  const n = (m?.[1] ?? "").toLowerCase();
  return n.endsWith("awk") ? "awk" : n.startsWith("perl") ? "perl" : n === "ruby" ? "ruby" : "other";
}
/**
 * F-vlad-350 (T20261130-01): satır içi programdaki zararsız `$`/`>` kullanımları ayıklanır (yanlış pozitif): awk/perl alan başvurusu (`$1`, `$NF`, `$F[0]`, `$_`) ve awk karşılaştırması
 * (`$3 > 5`, `NR>1{…}`). awk'ta `>` yalnız `print`/`printf` içinde yönlendirmedir: programda `print` yoksa ya da tüm `>` ilk `{`ten önceyse (desen kısmı) karşılaştırmadır;
 * `print` eylemi hep bir `{` bloğundadır, bu yüzden yönlendirme `>` ilk `{`ten sonra kalır ve reddedilir. Geri kalan `$`/`>` (perl `>`, `$ENV`, `${`, `$(…)`) eskisi gibi ret.
 */
function safeProg(prog: string, kind: string): string {
  let p = prog.replace(kind === "awk" ? /\$(?:\d+|NF(?![\w]))/g : /\$(?:\d+|_(?!\w)|F(?=\[))/g, " ");
  if (kind === "awk") { const gt = p.lastIndexOf(">"), f = p.indexOf("{"); if (gt >= 0 && (!/print/i.test(p) || (f >= 0 && gt < f))) p = p.replace(/>/g, " "); }
  return p;
}
/** awk/perl satır içi program + dosya işleneni (`awk '/x/{print}' P`, `perl -ne '…' P`): program yazamıyorsa işlenenler okumadır; işlenen sözcükleri döner (null = kalıp değil). */
function operandReads(raw: string, kind: string): Set<string> | null {
  const w = shWords(raw);
  const k = w.findIndex((x) => INTERP.test(" " + fold(x.w)));
  if (k < 0 || (kind !== "awk" && kind !== "perl")) return null;
  let i = k + 1, prog: string | undefined;
  if (kind === "awk") {
    while (i < w.length && w[i]!.w.startsWith("-")) {
      const f = w[i]!.w;
      if (f === "-F" || f === "-v") i += 2; else if (/^-F\S/.test(f)) i += 1; else return null;
    }
    prog = w[i++]?.w;
  } else {
    let np = false;
    while (i < w.length && w[i]!.w.startsWith("-")) {
      const f = w[i]!.w;
      if (/^-[nplaw0-9]+$/.test(f)) { np = np || /[np]/.test(f); i++; }
      else if (/^-[nplaw0-9]*e$/.test(f)) { np = np || /[np]/.test(f); prog = w[i + 1]?.w; i += 2; break; }
      else return null;
    }
    if (!np) return null;
  }
  if (prog !== undefined) prog = safeProg(prog, kind);
  if (prog === undefined || /[>|`$]|&\s*\{|::|\bsystem\b|\bgetline\b|@|\b(?:open|close|exec|qx|unlink|rename|require|eval|do|use|sysopen|binmode|select|pipe|fork|kill|chmod|chown|utime|truncate|mkdir|rmdir|syscall|link|symlink|readpipe|shift|pop|argv|env|environ|print\s*\{|printf\s*\{)\b/i.test(prog)) return null;
  const ops = w.slice(i).map((x) => x.w);
  if (ops.length === 0 || ops.length > 64 || ops.some((x) => x.length < 3 || /^-|[=<>|;&\s]/.test(x) || x === "-")) return null; // boş/çok kısa işlenen artığı siler; çok işlenen ikinci dereceden tarama (B3/B7)
  return new Set(ops);
}
/** Yorumlayıcı segmentinde korunan yol yalnız okuma kalıplarındaysa: tarama metni (okuma kalıpları silinmiş) ve işlenen kümesi; değilse null (tüm segment taranır). */
function interpReadScan(clean: string, raw: string, foldedClean: string, foldedCmd: string): { text: string; drop: Set<string> } | null {
  const kind = interpKind(foldedClean);
  if (INTERP_WRITE.test(foldedCmd) || (OPEN_WORD.test(foldedCmd) && OPEN_MODE.test(foldedCmd)) || INTERP_FLAG_I.test(foldedClean)) return null;
  if (kind !== "other" && SHELLISH.test(foldedClean)) return null;
  if (ENV_INJECT.test(foldedCmd)) return null; // PERL5OPT/RUBYOPT/NODE_OPTIONS enjeksiyonu: komutun neresinde olursa olsun
  let text = clean;
  const ins: string[] = [];
  for (const r of READ_FORMS) text = text.replace(r, " ");
  const ws = shWords(raw, ins);
  const progFlag = kind === "awk" || ws.some((x) => !x.q && /^-[A-Za-z]*[ceE]$|^--(?:eval|print)$/.test(x.w)); // yorumlayıcıda program bayrağı: stdin veri (program `-c`/`-e`ten gelir; aksi halde stdin program olurdu)
  if (preloads(ws, interpName(foldedClean))) return null; // ön yükleme (`node -r`, `perl -M`/`-I`, `ruby -r`): kanca betiği programın okuduğu dosyayı değiştirebilir
  const drop = operandReads(raw, kind) ?? new Set<string>();
  // `python3 -c '…' < korunan`: stdin yönlendirmesi okumadır. Yalnız yönlendirme biçimi (`< yol`) silinir; programın içindeki aynı yol anması kalır ve denetlenir
  if (progFlag) for (const x of ins) text = text.split(new RegExp(String.raw`<\s*${x.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![^\s;&|<>()])`, "g")).join(" ");
  const residue = drop.size === 0 ? text : text.split(/\s+/).filter((x) => !drop.has(x)).join(" "); // işlenen yolları (tam belirteç eşleşmesi) artık denetimine girmez
  if (READ_RESIDUE.test(fold(kind === "awk" ? residue.replace(/\$0/g, " ") : residue))) return null; // artakalan program yolu başka çağrıya taşıyabilir (awk'ta `$0` kayıt metnidir, betik adı değil)
  return { text, drop };
}
/** Ayrı değer alan uzun seçenekler (`--suffix .bak`, `--exclude x`): değer işlenen sayılmaz. */
const VALUE_LONG = new Set(["--suffix", "--exclude", "--include", "--filter", "--exclude-from", "--include-from", "--rsh", "--chmod", "--chown", "--rsync-path", "--files-from"]);
/** Değer almayan bilinen uzun seçenekler; başka her uzun seçenek (kısaltmalar dahil) hedeften emin olunamaması sayılır. */
const KNOWN_LONG = new Set(["--recursive", "--archive", "--force", "--verbose", "--preserve", "--update", "--dry-run", "--no-clobber", "--remove-destination", "--parents", "--dereference", "--no-dereference", "--interactive", "--relative", "--backup", "--compress", "--progress", "--delete", "--partial", "--human-readable", "--times", "--perms", "--links", "--checksum", "--quiet", "--no-target-directory"]);
/** Komut başına ayrı değer alan kısa seçenek harfleri; `t` yalnız cp/install'da hedef dizindir (rsync `-t` = zaman damgası). */
const VALUE_SHORT: Record<string, string> = { cp: "S", install: "Smog", rsync: "eBTfM", scp: "PioFScClJD" };
const CONTENT_SRC = "\0content";
/** Kopyalama komutu (cp/install/rsync/scp) için hedef ve kaynak işlenenler; hedeften emin olunamıyorsa null (çağıran tüm argümanları denetler). */
function copyInfo(raw: string, cmdName: string): { dests: string[]; synth: Array<{ c: string; s: string }> } | null {
  if (!(cmdName in VALUE_SHORT)) return null;
  const w = shWords(raw);
  const k = w.findIndex((x) => fold(basename(x.w)).toLowerCase() === cmdName);
  if (k < 0) return null;
  const args = w.slice(k + 1);
  if (args.some((x) => /[$()#{}\s]|^[<>]/.test(x.w) || (x.q && /^[#<>]/.test(x.w)) || x.w === ";" || x.w === "+" || x.w === "-exec")) return null;
  if (args.some((x) => /^--remove-(?:source|sent)-files$/.test(x.w))) return null;
  const ops: string[] = [], tgt: string[] = [];
  let endOpts = false;
  const valLetters = VALUE_SHORT[cmdName]!, tShort = cmdName === "cp" || cmdName === "install";
  for (let i = 0; i < args.length; i++) {
    const x = args[i]!.w;
    if (endOpts || !x.startsWith("-") || x === "-") { ops.push(x); continue; }
    if (x === "--") { endOpts = true; continue; }
    if (x.startsWith("--")) {
      const name = x.split("=")[0]!, hasVal = x.includes("=");
      if (name === "--backup-dir") return null; // rsync: yedek dizini hedef gibi yazılır (B5)
      if (name === "--target-directory") { if (hasVal) tgt.push(x.slice(x.indexOf("=") + 1)); else if (args[i + 1] !== undefined) tgt.push(args[++i]!.w); }
      else if (VALUE_LONG.has(name)) { if (!hasVal) i++; }
      else if (!KNOWN_LONG.has(name) || hasVal) return null;
      continue;
    }
    if (!/^-[A-Za-z]+$/.test(x)) return null;
    for (let j = 1; j < x.length; j++) {
      const ch = x[j]!, last = j === x.length - 1;
      if ((cmdName === "cp" && "lsH".includes(ch)) || (cmdName === "install" && ch === "d")) return null; // cp sabit/sembolik bağ, install -d: hedef belirsiz (B4/B6)
      if (valLetters.includes(ch) || (ch === "t" && tShort)) {
        if (!last) return null; // `-m644`, `-t<dizin>`: bitişik değer
        if (args[i + 1] !== undefined) { const v = args[++i]!.w; if (ch === "t") tgt.push(v); }
      }
    }
  }
  const slash = (d: string): string => d.replace(/\/+$/, "");
  if (tgt.length === 0 && ops.length < 2) return null; // tek işlenen: hedef/kaynak belirsiz
  if (tgt.some((t) => t === "")) return null; // `--target-directory= x`: boş değer
  if (tgt.length > 1 || ops.length > 200) return null; // birden çok -t ya da çok işlenen: aday sayısı sınırı (B3, kanca zaman aşımı)
  const dests = tgt.length > 0 ? tgt : [ops[ops.length - 1]!];
  const srcs = tgt.length > 0 ? ops : ops.slice(0, -1);
  const synth: Array<{ c: string; s: string }> = [];
  for (const s of srcs) { // kaynak taban adı hedefin altında oluşur: `cp -R fake/.claude ~/` → `~/.claude` (rsync `src/` = içerik, dizin değil)
    if (s.endsWith("/") || /(?:^|\/)\.$/.test(s)) { for (const d of dests) synth.push({ c: d, s: CONTENT_SRC }); continue; } // içerik kopyası (`src/`, `src/.`; BSD/macOS `cp -R src/ dst` de içeriği kopyalar): hedefin altında ne oluşacağı bilinmez → hedef korunan dizinin atası/eşi olamaz
    const b = basename(slash(s));
    if (b && b !== "." && b !== "..") for (const d of dests) synth.push({ c: `${slash(d)}/${b}`, s });
  }
  return { dests, synth };
}
const COPY_CMD = /(?:^|\s)(?:\S*\/)?(cp|install|rsync|ln|scp|tar|unzip)(?=\s|$)/gi;
const SEP_TOKEN = /[\s;&|<>(),='"`]+/;

/** Komutu tırnak dışındaki ayraçlarda (`;`, `&&`, `||`, `|`, `(`, `$(`, backtick, satır sonu) parçalara böler; tırnak içeriği kalır, tırnak/ters bölü karakterleri atılır. */
function segments(cmd: string): string[] { return segmentsEx(cmd).map((x) => x.s); }
/** `pre`/`post`: parçayı açan/kapatan ayraç (`&&`/`||` birleşik); cd'nin kapsamını (alt kabuk/boru/arka plan) anlamak için. */
/** `$(`/ters tırnak ikamesinin kapanış karakterinin indeksi (kapanış yoksa `c.length`); tek/çift tırnak, `\` kaçışı ve iç içe ikame izlenir (`$(echo "a)b")`). */
function substEnd(c: string, i: number, nest = 0): number {
  const n = c.length;
  if (nest > 40) return n;
  if (c[i] === "`") { for (let j = i + 1; j < n; j++) { if (c[j] === "\\") j++; else if (c[j] === "`") return j; } return n; }
  let depth = 1, q: string | null = null;
  for (let j = i + 2; j < n; j++) {
    const ch = c[j]!;
    if (q === "'") { if (ch === "'") q = null; continue; }
    if (ch === "\\") { j++; continue; }
    const sub = ch === "`" || (ch === "$" && c[j + 1] === "(");
    if (q === '"') { if (ch === '"') q = null; else if (sub) j = substEnd(c, j, nest + 1); continue; }
    if (ch === "'" || ch === '"') { q = ch; continue; }
    if (sub) { j = substEnd(c, j, nest + 1); continue; }
    if (ch === "(") depth++; else if (ch === ")" && --depth === 0) return j;
  }
  return n;
}
/** İç içe ikame sınırı aşıldı: checkBash fail-closed reddeder. */
const DEEP = "\0deep";
function segmentsEx(cmd: string, depth = 0): { s: string; raw: string; pre: string; post: string }[] {
  const out: { s: string; raw: string; pre: string; post: string }[] = []; let cur = "", pre = "", st = 0; let q: string | null = null;
  const extras: { s: string; raw: string; pre: string; post: string }[] = [];
  const c = cmd.replace(/\\\r?\n/g, "");
  for (let i = 0; i < c.length; i++) {
    const ch = c[i]!;
    if (q) {
      if (q === '"' && ch === "\\" && i + 1 < c.length && '"\\$`'.includes(c[i + 1]!)) { cur += c[++i]!; continue; } // kabukta çift tırnak içinde `\"` tırnağı kapatmaz
      if (q === '"' && (ch === "`" || (ch === "$" && c[i + 1] === "("))) { const e = substEnd(c, i), body = c.slice(i + (ch === "$" ? 2 : 1), e); if (depth < 4) extras.push(...segmentsEx(body, depth + 1)); else extras.push({ s: DEEP, raw: DEEP, pre: "", post: "" }); cur += (ch === "$" ? "$( " : "` ") + body + (ch === "$" ? " )" : " `"); i = e; continue; } // komut ikamesi: dış segment bütün kalır, gövde ayrıca denetlenir
      if (ch === q) q = null; else cur += ch;
      continue;
    }
    if (ch === '"' || ch === "'") { q = ch; continue; }
    if (ch === "\\") { cur += c[++i] ?? ""; continue; }
    if (ch === "`" || (ch === "$" && c[i + 1] === "(")) { const e = substEnd(c, i), body = c.slice(i + (ch === "$" ? 2 : 1), e); if (depth < 4) extras.push(...segmentsEx(body, depth + 1)); else extras.push({ s: DEEP, raw: DEEP, pre: "", post: "" }); cur += (ch === "$" ? "$( " : "` ") + body + (ch === "$" ? " )" : " `"); i = e; continue; } // tırnaksız `$(…)`/`…`: aynı (`cp $(dirname x)/a P`)
    if (ch === "|" && c[i - 1] === ">") { cur += ch; continue; } // F-vlad-412: `>|` noclobber yönlendirmesi bölünmez
    if (ch === "&" && (c[i - 1] === ">" || c[i - 1] === "<" || c[i + 1] === ">")) { cur += ch; continue; } // `>&`, `<&`, `&>` yönlendirmesi bölünmez (`cp a 2>&1 P`, `echo x >& P`)
    if (";&|(`\n".includes(ch)) { out.push({ s: cur, raw: c.slice(st, i), pre, post: (ch === "&" || ch === "|") && c[i + 1] === ch ? ch + ch : ch }); cur = ""; pre = ch; st = i + 1; continue; }
    cur += ch;
  }
  out.push({ s: cur, raw: c.slice(st), pre, post: "" });
  out.push(...extras);
  return out.map((x) => ({ ...x, s: x.s.trim(), raw: x.raw.trim() })).filter((x) => x.s);
}
/** Komut konumundaki `vlad mode <x>`: segment başı, öncesinde yalnız ortam atamaları/sarmalayıcılar (env, sudo, npx, node …) olabilir. */
const MODE_CMD = /^(?:[\w.-]+=\S*\s+|(?:env|command|exec|nohup|time|sudo|npx|tsx|node)\b(?:\s+-\S+(?:\s+[A-Z_]+)?)*\s+)*(?:\S*[/\\])?(?:vlad|cli)(?:\.(?:cmd|exe|js|mjs|ts|ps1))?(?:\s+-\S+)*\s+mode\b\s*(\S*)/i;
const SHELL_C = /(?:^|[\s;&|(])(?:ba|z|da)?[sſ]h\s+(?:-\S+\s+)*-\w*c\s+(?:"((?:[^"\\]|\\.)*)"|'([^']*)')|\beval\s+(?:"((?:[^"\\]|\\.)*)"|'([^']*)')/gi;

/** F-vlad-411: zsh alternasyon/grup jokeri `(a|b)` ya da `(a)` (öncesi `$` değil, içinde boşluk/parantez yok, tırnak dışı) → brace `{a,b}` (`segments` `(` ve `|`'da böldüğü için önceden çevrilir). */
function altLoose(cmd: string): string {
  let out = "", q: string | null = null; // tırnak içi (`python3 -c "open('x','w')"`) kabuk jokeri değildir
  for (let i = 0; i < cmd.length; i++) {
    const ch = cmd[i]!;
    if (q) { if (ch === q) q = null; out += ch; continue; }
    if (ch === '"' || ch === "'") { q = ch; out += ch; continue; }
    if (ch === "\\") { out += ch + (cmd[++i] ?? ""); continue; }
    if (ch === "(" && cmd[i - 1] !== "$") {
      const close = cmd.slice(i + 1).search(/[()\s]/);
      if (close >= 0 && cmd[i + 1 + close] === ")") { // `(a|b)` → `{a,b}` (brace kolu: noktalı ad ve `/` içeren alternatif tam doğru açılır); tek alternatifli `(a)` → `{a,a}`
        const body = cmd.slice(i + 1, i + 1 + close);
        out += body.includes("|") ? `{${body.replace(/\|/g, ",")}}` : `{${body},${body}}`;
        i += close + 1; continue;
      }
    }
    out += ch;
  }
  return out;
}
const DESTROY = /(?:^|\s)(?:\S*\/)?(?:rm|mv|rmdir|unlink|shred|trash(?:-put)?)(?=\s|$)/i;
const COPYISH = /(?:^|\s)(?:\S*\/)?(?:cp|install|rsync|ln|scp|tar|unzip)(?=\s|$)/i;
const CD_PRE = new Set(["{", "then", "do", "else", "!", "builtin", "command", "if", "elif", "while", "until", "time"]);
/** Segmentte `cd`/`pushd`/`chdir` (başta ya da `{`/`then`/`builtin` … sonrası); seçenekler atlanır, yönlendirme hedef sayılmaz. target yoksa HOME. */
function cdOf(seg: string): { target?: string } | null {
  const w = seg.split(/\s+/).filter(Boolean);
  const i = w.findIndex((x, k) => /^(?:cd|pushd|chdir)$/i.test(x) && (k === 0 || CD_PRE.has(w[k - 1]!.toLowerCase())));
  if (i < 0) return null;
  let k = i + 1;
  while (k < w.length && /^(?:--|-[LPe@]+)$/.test(w[k]!)) k++;
  const t = w[k];
  return t === undefined || /^\d*[<>]/.test(t) ? {} : { target: t.replace(/[;)]+$/, "") };
}
/** F-vlad-426: olası cwd adayı üst sınırı (başlangıç dahil). Her yazıcı belirteç her adaya karşı denetlenir (aday × belirteç); sınırsız liste 16 KB'ta 10 sn kanca zaman aşımını aşıyordu. */
const MAX_CWD_CANDIDATES = 8;
/** F-vlad-426: tek çağrıda en çok (belirteç × aday cwd) yol denetimi; aşılırsa ret (zaman aşımı fail-open yerine). Gerçek komut (≪ 4 KB, ≤ 8 aday) ≪ bu sayı. Rust: `PATH_CHECK_BUDGET`. */
const PATH_CHECK_BUDGET = 12_000;
let pathChecks = 0; // checkWorkerMode başında sıfırlanır (`bash -c` iç içe denetimleri dahil tüm çağrı)
const overBudget = (): string | null => (++pathChecks > PATH_CHECK_BUDGET ? `${WHY} (komut çok karmaşık: yol denetimi bütçesi ${PATH_CHECK_BUDGET} aşıldı)` : null);
const RELATIVE_PROTECTED_NAME = ["settings.json", "settings.local.json", "vlad.config.json", "vlad.config.local.json"];

function checkBash(cmd: string, kbDir: string | null, ctx0: GuardCtx, depth: number): string | null {
  for (const m of cmd.matchAll(SHELL_C)) { // `bash -c '…'` / `eval '…'` yükü ayrıca denetlenir
    const inner = m[1] ?? m[2] ?? m[3] ?? m[4];
    if (inner && depth < 3) { const r = checkBash(inner, kbDir, ctx0, depth + 1); if (r) return r; }
  }
  cmd = altLoose(cmd);
  let cwdUnknown = false, cdOverflow = false; // cdOverflow: aday sınırı aşıldı; ilk yol denetiminde ret (yapışkan)
  const guardCost = (): string | null => (cdOverflow ? `${WHY} (çok sayıda olası çalışma dizini: kesin olmayan cd en çok ${MAX_CWD_CANDIDATES - 1})` : overBudget());
  let ctxs: GuardCtx[] = [ctx0]; // olası cwd'ler: `cd` kesin kapsamdaysa değiştirir, alt kabuk/boru/arka plan/`||` ise eskisi de kalır (fail-closed)
  if (secretHit(cmd)) return `${WHY} (anahtar: gizli mod anahtarına dokunulamaz)`; // okuma bağlamı dahil: anahtarı sızdırmak da yetki sayılır
  // Windows: segments() ters eğik çizgiyi kabuk kaçışı sayıp siler (C:\Users → C:Users); sürücü harfli joker yolları kaçmasın diye ham sözcükler de denetlenir (yalnız daha sıkı)
  const foldedCmd = fold(cmd).replace(STD_WRITE, "");
  let rawToks = cmd.split(/[\s;&|()]+/).filter(Boolean); // segmentten bağımsız: ilk denetimden sonra boşaltılır (T20261130-03 tur 2: segment × sözcük karesel)
  const heredocInterp = HEREDOC.test(cmd) && INTERP.test(fold(cmd)); // heredoc gövdesi ayrı segment: yorumlayıcı komutunun tüm segmentleri yazıcı sayılır, okuma beyaz listesi yok
  const allSegs = segmentsEx(cmd);
  const protVars = protectedVars(allSegs.map((x) => x.s), kbDir, ctx0);
  for (const { s: seg, raw, pre, post } of allSegs) {
    if (seg === DEEP) return `${WHY} (komut ikamesi çok derin iç içe)`;
    const mm = MODE_CMD.exec(fold(seg)); // K1: komut adı PATH'te APFS ile çözülür (katlama yalnız eşleşmede; yollar ham kalır)
    if (mm && mm[1]!.toLowerCase() !== "status") return `${WHY}; yalnız \`vlad mode status\` serbest`;
    const clean = seg.replace(/\d*>&\d+|&?\d*>>?\s*\/dev\/null/g, " "); // 2>&1, >/dev/null yazma değildir
    const foldedClean = fold(clean);
    // ters kural (K1/K2 tur 2): yorumlayıcı komutunda korunan yol yalnız dar okuma kalıplarında (READ_FORMS, awk/perl dosya işleneni) geçer; geri kalan her anma (argv, betik, -m, yazma) eskisi gibi reddedilir
    const writeTool = WRITE_TOOL.test(foldedClean);
    const interp = INTERP.test(foldedClean) && !READ_CMDS.test(foldedClean);
    const tools = writeTool || interp || heredocInterp;
    // F-vlad-350 (T20261130-01): korunan yol başka segmentte bir değişkene atanmış ve yorumlayıcı onu ortamdan (`os.environ`, `ENVIRON`, `process.env`, `$ENV`) ya da `$VAR` ile okuyor → okuma beyaz listesi geçersiz (yol bu segmentte görünmez)
    if ((interp || heredocInterp) && protVars.length > 0 && (ENV_ACCESS.test(foldedClean) || protVars.some((n) => new RegExp(`\\$\\{?${n}(?![\\w])`).test(seg)))) return `${WHY} (değişken dolaylaması: korunan yol bir değişkene atanıp yorumlayıcıda okunuyor)`;
    const rs = interp && !writeTool && !heredocInterp ? interpReadScan(clean, raw, foldedClean, foldedCmd) : null;
    const scan = rs?.text ?? clean;
    // yorumlayıcı programında kapanmamış `[` (`d['x']` → `d[`) dosya adı değil program parçasıdır: joker/geçersiz-regex "reddet" kuralı uygulanmaz
    const bracketed = interp && !writeTool && !heredocInterp; // `[` içeren belirteç (`%w[P`, `qw[P]`, `d[`): önek program parçası, `[` sonrası ayrı aday (B2)
    const toks = scan.split(SEP_TOKEN).filter((t) => Boolean(t) && !rs?.drop.has(t)).flatMap((t) => (bracketed ? bracketParts(t) : [t])); // F-vlad-350: yorumlayıcı yalnız yazma göstergesiyle. K1:ſed, baſh, inſtall, awK
    const redirectTargets = [...clean.matchAll(/>[>|&]?\s*([^\s;&|<>()]+)/g)].map((x) => x[1]!); // `>|` noclobber (F-vlad-412)
    for (const t of [...clean.split(/\s+/), ...rawToks]) if (globReachesSecret(t)) return `${WHY} (anahtar: joker gizli dizine açılabilir: ${t})`;
    rawToks = []; // ham sözcükler bir kez denetlendi (sonuç segmente bağlı değil)
    const destroy = DESTROY.test(foldedClean), copyish = COPYISH.test(foldedClean);
    // kopyalamada yalnız hedef işlenenler dizin-yazma sayılır (kaynak dizin okumadır); hedeften emin olunamazsa (null) tüm argümanlar denetlenir
    const copyNames = copyish && !destroy ? [...foldedClean.matchAll(COPY_CMD)].map((m) => m[1]!.toLowerCase()) : [];
    const cinfo = copyNames.length === 1 ? copyInfo(raw, copyNames[0]!) : null;
    const dests = cinfo ? cinfo.dests : null; // F-vlad-350: kopyalamada yalnız hedef işlenenler dizin-yazma sayılır (kaynak dizin okumadır)
    const kbUnder = (t: string) => kbDir !== null && norm(expand(t)).startsWith(norm(kbDir) + "/");
    // F-vlad-408/409: SEP_TOKEN virgülde böler; `{a,b}` süslü sözcükler boşlukla bölünmüş haliyle de denetlenir
    for (const t of tools ? [...toks, ...scan.split(/\s+/).filter((x) => x.includes("{") && !rs?.drop.has(x)), ...redirectTargets] : redirectTargets) {
      let hit: string | null = null;
      for (const ctx of ctxs) { // segmentin kendi yönlendirmeleri cd'den ÖNCEKİ cwd'ye göre (kabuk yönlendirmeyi cd'den önce açar)
        const ob = guardCost(); if (ob) return ob;
        hit = protectedPath(t, kbDir, ctx, true) ?? (kbUnder(t) ? "kb" : null) ?? (tools && (destroy || copyish) && (dests === null || dests.some((w) => w === t || w.includes(t))) ? dirProtected(t, kbDir, ctx, destroy) : null) ?? (interp && rs === null ? dirProtected(t, kbDir, ctx, false) : null); // yazıcı yorumlayıcıda korunan dizinin kendisi (`shutil.rmtree('~/.claude')`, `rm_rf`)
        if (hit) break;
      }
      if (hit) return `${WHY} (${hit}: ${t})`;
      if (cwdUnknown && !isAbsolute(t) && !/^[~$]/.test(t)) { // çözülemeyen cd sonrası göreli yol: korunan dosya adı her dizinde reddedilir
        const nb = basename(t.replace(/\\/g, "/"));
        if (RELATIVE_PROTECTED_NAME.some((s) => globHits(nb, s))) return `${WHY} (cd çözülemedi: göreli ${t})`;
      }
    }
    if (tools && cinfo) { // kaynak taban adı hedefin altında oluşur: `cp -R fake/.claude ~/` → `~/.claude` (yalnız korunan dizinin kendisi; "herhangi bir .claude" kuralı uygulanmaz)
      // kaynak korunan dizinin kendisi değilse (sahte `.claude`) aday "herhangi bir `.claude`" kuralıyla da denetlenir (B1)
      for (const { c: cand, s: src } of cinfo.synth) for (const ctx of ctxs) {
        const ob = guardCost(); if (ob) return ob;
        const content = src === CONTENT_SRC, srcProt = !content && dirProtected(src, kbDir, ctx, false, false) !== null;
        let h = dirProtected(cand, kbDir, ctx, content, !content && !srcProt);
        if (!h && srcProt && fold(basename(cand)).toLowerCase() === ".claude") { // gerçek `.claude` çalışma dizinine/atasına kopyalanırsa orada `.claude/settings.json` oluşur (N2)
          const d = resolve(ctx.cwd ?? ".", expand(dirname(cand))).replace(/\/+$/, ""), cw = resolve(ctx.cwd ?? ".").replace(/\/+$/, "");
          if (cw === d || cw.startsWith(d + "/")) h = "settings";
        }
        if (h) return `${WHY} (${h}: ${cand})`; }
    }
    const cd = cdOf(seg); // cd en sonda uygulanır: aynı segmentin yönlendirmeleri eski cwd'ye göre denetlendi
    if (cd) { // çözülemeyen hedef (`$VAR`, `-`, joker) → cwdUnknown: sonraki göreli settings/vlad.config adlı yazma reddedilir (fail-closed)
      const t = cd.target;
      let next: string | null = null;
      if (t === undefined) next = homedir();
      else if (t !== "-" && !/[$*?[{~`]/.test(expand(t))) next = resolve(ctxs[ctxs.length - 1]!.cwd ?? ".", expand(t.replace(/\\/g, "/")));
      else cwdUnknown = true;
      if (next !== null) {
        const certain = (post === ";" || post === "\n" || post === "&&") && !"(`|".includes(pre || " ") && !seg.includes(")");
        const nc = { ...ctxs[ctxs.length - 1]!, cwd: next };
        const nx = certain ? [nc] : [...ctxs.filter((x) => x.cwd !== next), nc]; // aynı dizin tekrarı aday eklemez (son = geçerli cwd)
        // F-vlad-426: aday × belirteç zaman aşımı (fail-open) yerine ret — ama yalnız sonra bir yol denetimi (yazıcı belirteç/yönlendirme) gelirse (review: `(cd pN && npm test) && …` × 8)
        if (nx.length > MAX_CWD_CANDIDATES) cdOverflow = true; else ctxs = nx;
      }
    }
  }
  return null;
}

const secretReal = (): string => norm(real(sdir()));
const insideSecret = (x: string): boolean => { const n = norm(x), sd = secretReal(); return n === sd || n.startsWith(sd + "/"); };
const ancestorOfSecret = (x: string): boolean => { const n = norm(x); return n === "" || secretReal().startsWith(n + "/"); };

/** Okuma aracı yolu gizli dizine çözülüyor mu (`base` = göreli yolun çözüldüğü dizin): `~`, `..`, symlink (tam realpath), joker kökü. `dirRoot`: arama kökü; gizli dizinin ATASI (HOME, `/`) da reddedilir (özyinelemeli arama içeri iner). */
function readsSecret(p: string, base: string, dirRoot: boolean): boolean {
  if (secretHit(p)) return true;
  // Windows: resolve ters eğik çizgi döndürür; joker kökü `/` ile kesildiği için ileri eğik çizgiye normalize edilir (aksi halde kök "/" sanılıp her yol ret olurdu)
  const abs = resolve(base, expand(p.replace(/\\/g, "/"))).replace(/\\/g, "/");
  const cut = abs.search(/[*?[{]/);
  if (cut < 0) { const f = real(abs); return insideSecret(f) || insideSecret(abs) || (dirRoot && (ancestorOfSecret(f) || ancestorOfSecret(abs))); }
  // joker: ilk jokerden önceki dizin (süslü parantez dahil) tam realpath ile çözülür; gizli dizinin içi ya da atası ise reddedilir (ad jokeri atadan erişebildiği için)
  const root = real(abs.slice(0, cut).replace(/[^/]*$/, "") || "/");
  return insideSecret(root) || ancestorOfSecret(root);
}
const DOTDOT = /(^|\/)\.\.(\/|$)/;
/** Okuma aracı denetimi: kök (path ya da cwd), `file_path`; göreli `pattern`/`glob` hem cwd'ye hem araç path'ine göre çözülür (biri isabet → ret); jokerli desende `..` doğrudan ret. */
function checkReadTool(tool: string, input: Record<string, unknown> | undefined, ctx: GuardCtx): string | null {
  const cwd = ctx.cwd ?? ".";
  const str = (k: string): string | undefined => { const v = input?.[k]; return typeof v === "string" ? v : undefined; };
  const hint = (k: string, v: string): string => `${WHY} (okuma: gizli mod anahtarı/approver dizini ${k}: ${v})`;
  const file = str("file_path");
  if (file !== undefined && readsSecret(file, cwd, false)) return hint("file_path", file);
  if (tool === "Read") return null; // Read yalnız file_path okur; arama kökü (cwd/atalar) yok (F-vlad-347)
  const root = str("path");
  if (readsSecret(root ?? ".", cwd, true)) return hint(root === undefined ? "kök(cwd)" : "path", root ?? cwd); // path verilmezse etkin kök cwd'dir
  const rootAbs = resolve(cwd, expand((root ?? ".").replace(/\\/g, "/")));
  for (const k of tool === "Glob" ? ["pattern", "glob"] : ["glob"]) {
    const v = str(k);
    if (v === undefined) continue;
    if (GLOB.test(v) && DOTDOT.test(v.replace(/\\/g, "/"))) return `${WHY} (okuma: jokerli desende '..' yasak ${k}: ${v})`;
    for (const b of new Set([cwd, rootAbs])) if (readsSecret(v, b, true)) return hint(k, v);
  }
  return null;
}

/** Bash: `~`/`$HOME`/mutlak yolla başlayan jokerli/süslü sözcük gizli dizine (ya da içine) açılabilir mi. Kabuk kuralı: baştaki nokta yalnız noktayla başlayan desenle eşleşir (`*` .vlad-secret'ı açmaz; `.*`, `.v*`, `.?lad-secret` açar). */
const braceExpand = (s: string, n = 0): string[] => {
  const m = /\{([^{}]*)\}/.exec(s);
  if (!m || n > 4 || !m[1]!.includes(",")) return [s];
  // K1 (T20261127-25): 64'e ulaşınca dur; tümünü üretip kesmek 5×60 grupta 60^5 çağrıyla kancayı askıda bırakıyordu (fail-open)
  const out: string[] = [];
  for (const alt of m[1]!.split(",")) {
    out.push(...braceExpand(s.slice(0, m.index) + alt + s.slice(m.index + m[0].length), n + 1));
    if (out.length >= 64) break;
  }
  return out.slice(0, 64);
};
/** Kabuk `{x..y}` dizisi (virgülsüz brace) → `*` (fail-closed üst küme; braceExpand yalnız virgüllü grubu açar). */
const seqLoose = (s: string): string => s.replace(/\{[^{},]*\.\.[^{},]*\}/g, "*");
/**
 * Köşeli parantez ifadesi JS regex'te yanlış okunur → `?` (fail-closed): POSIX sınıfı (`[[:lower:]]`, birden çok: `[[:alpha:][:digit:]]`),
 * collating (`[[.o.]]`), eşdeğerlik (`[[=o=]]`) ya da `]` ile başlayan (`[]n]`, `[!]x]`) sınıf. F-vlad-410: tek sınıf regex'i çoklu sınıfı kaçırıyordu; tarayıcı.
 */
function bracketLoose(s: string): string {
  let out = "", i = 0;
  const noClose = new Set<string>(); // review: `[:`/`[.`/`[=` kapanışı bir kez bulunamadıysa sonrası da yok (doğrusal tarama; kübik DoS → hook zaman aşımı fail-open'dı)
  while (i < s.length) {
    if (s[i] !== "[") { out += s[i++]; continue; }
    let j = i + 1, odd = false;
    if (s[j] === "!" || s[j] === "^") j++;
    if (s[j] === "]") { odd = true; j++; }
    let end = -1;
    for (; j < s.length; j++) {
      const c = s[j]!, n = s[j + 1];
      if (c === "[" && n !== undefined && ":.=".includes(n) && !noClose.has(n)) {
        const close = s.indexOf(n + "]", j + 2);
        if (close >= 0) { odd = true; j = close + 1; continue; }
        noClose.add(n);
      }
      if (c === "]") { end = j; break; }
    }
    if (end < 0) { out += s.slice(i); break; } // kapanış yok: sonraki hiçbir `[` de kapanamaz (aksi `]` bu taramada bulunurdu) → kalanı düz metin
    out += odd ? "?" : s.slice(i, end + 1);
    i = end + 1;
  }
  return out;
}
/** Açılım sınırı (64 alternatif / 4 derinlik) aşıldı mı: kalan virgüllü grup ya da tam 64 açılım → fail-closed. */
const braceCapped = (alts: string[]): boolean => alts.length >= 64 || alts.some((a) => /\{[^{}]*,[^{}]*\}/.test(a));
/** K1: ham çift (kabuk `?` ß'ye açılır) ya da iki tarafı APFS katlanmış çift (gizli dizin yolu ß içerebilir) eşleşirse isabet. */
function segMatches(globSeg: string, name: string): boolean { globSeg = bracketLoose(globSeg); return segMatch1(globSeg, name) || segMatch1(fold(globSeg), fold(name)); }
function segMatch1(globSeg: string, name: string): boolean {
  if (!/[*?[]/.test(globSeg)) return globSeg.toLowerCase() === name.toLowerCase();
  if (name.startsWith(".") && !globSeg.startsWith(".")) return false;
  const re = globSeg.replace(/[.+^${}()|\\]/g, "\\$&").replace(/\[!/g, "[^").replace(/\*+/g, ".*").replace(/\?/g, ".");
  try { return new RegExp(`^${re}$`, "i").test(name); } catch { return true; }
}
function globReachesSecret(tok: string): boolean {
  if (!/[*?[{]/.test(tok) || !/^\{?(~|\$\{?HOME\}?|\/|[A-Za-z]:[\\/])/.test(tok)) return false; // Windows sürücü harfli mutlak yol da (C:\… / C:/…); review tur 2: `{~/…,x}`
  const key = "\0glob\0" + tok, m = memo?.get(key); // T20261130-03 tur 2: aynı sözcük (`~*;` × N) bir kez açılır
  if (m !== undefined) return m === "1";
  const r = globReachesSecretUncached(tok);
  memo?.set(key, r ? "1" : "0");
  return r;
}
function globReachesSecretUncached(tok: string): boolean {
  const forms = [sdir(), real(sdir())].map((d) => d.replace(/\\/g, "/").split("/").filter(Boolean));
  const alts = braceExpand(seqLoose(expand(tok.replace(/\\/g, "/"))));
  if (braceCapped(alts)) return true; // açılım sınırı: fail-closed
  for (const alt of alts) {
    const gs = expand(alt).split("/").filter(Boolean);
    if (forms.some((sd) => gs.every((g, i) => i >= sd.length || segMatches(g, sd[i]!)))) return true;
  }
  return false;
}

const segsOf = (p: string): string[] => p.replace(/\\/g, "/").split("/").filter(Boolean);
/**
 * F-vlad-408/409: jokerli (`*?[` / `{a,b}`) yol korunan bir yola açılabiliyor mu. Yol mutlaklaştırılır, bileşenlere ayrılır;
 * jokerli her bileşen segMatches (ham + APFS katlı, baştaki nokta kuralı) ile korunan ada sınanır; `*` kestirmesi yok.
 * Jokersiz önek ayrıca realpath'lenir (symlink → ~/.claude). Hedefler: gizli dizin (ve altı), herhangi bir dizindeki `.claude/settings(.local).json`,
 * `<vladHome>/vlad.config(.local).json`, `<vladHome>/dist/hooks/**`, `<kb>/mode.json`.
 */
function globProtected(t: string, kbDir: string | null, ctx: GuardCtx): string | null {
  const forms = pathForms(t, ctx);
  if (forms === null) return "joker-sınırı"; // review tur 2: 64+ alternatif / 5+ grup sessizce kesilmesin
  const roots = (d: string): string[][] => [segsOf(d), segsOf(real(d))];
  const hits = (gs: string[], target: string[], prefix: boolean): boolean => (prefix ? gs.length >= target.length : gs.length === target.length) && target.every((s, i) => segMatches(gs[i]!, s));
  for (const gs of forms) {
    const n = gs.length;
    if (roots(sdir()).some((r) => hits(gs, r, true))) return "anahtar"; // jokerle gizli dizine yazma (`> ~/.vlad-secre*/mode.key`)
    if (n >= 2 && segMatches(gs[n - 2]!, ".claude") && SETTINGS.some((s) => segMatches(gs[n - 1]!, s))) return "settings";
    if (kbDir !== null && roots(kbDir).some((r) => hits(gs, [...r, "mode.json"], false))) return "mode.json";
    if (ctx.vladHome) {
      for (const r of roots(ctx.vladHome)) {
        if (hits(gs, [...r, "vlad.config.json"], false) || hits(gs, [...r, "vlad.config.local.json"], false) || hits(gs, [...r, "dist", "hooks"], true)) return "vlad";
      }
    }
  }
  return null;
}

/**
 * F-vlad-413: silme/taşıma (`destroy`) ya da kopyalama hedefi korunan KÖKÜN kendisi ya da atası mı (jokerle açılabilen dahil).
 * destroy: hedef, korunan dizinlerin (gizli dizin, `~/.claude`, kb, `<vladHome>/dist/hooks`) eşi ya da atasıdır (`rm -rf ~/.claude`, `rm -rf $VH/di*`, `mv ~/.cla* x`;
 * `<vladHome>` ve `dist` zincirde olduğundan dahil); herhangi bir dizinde adı `.claude` olan hedef de.
 * kopyalama: hedef bu dizinlerden birinin (+ `<vladHome>`, `<vladHome>/dist`) tam eşi (`cp x ~/.claude/`, `cp -t ~/.claude`, `cp -r hooks $VH/di?t`); ata dizine kopyalama serbest (dosya adı korunan olamaz).
 */
function dirProtected(t: string, kbDir: string | null, ctx: GuardCtx, destroy: boolean, anyClaude = true): string | null {
  const forms = pathForms(expand(t), ctx);
  if (forms === null) return null; // sınır aşımı protectedPath'te zaten reddedildi
  const home = segsOf(homedir());
  const dirs: Array<[string[], string]> = [];
  const add = (d: string, kind: string, tail: string[] = []): void => { for (const r of [segsOf(d), segsOf(real(d))]) dirs.push([[...r, ...tail], kind]); };
  add(sdir(), "anahtar"); dirs.push([[...home, ".claude"], "settings"]);
  if (kbDir !== null) add(kbDir, "kb");
  if (ctx.vladHome) { add(ctx.vladHome, "vlad", ["dist", "hooks"]); if (!destroy) { add(ctx.vladHome, "vlad", ["dist"]); add(ctx.vladHome, "vlad"); } }
  const eq = (gs: string[], target: string[]): boolean => gs.length === target.length && target.every((s, i) => segMatches(gs[i]!, s));
  const anc = (gs: string[], target: string[]): boolean => gs.length <= target.length && gs.every((g, i) => segMatches(g, target[i]!));
  for (const gs of forms) {
    if (anyClaude && gs.length > 0 && segMatches(gs[gs.length - 1]!, ".claude")) return "settings"; // herhangi bir dizindeki `.claude` (settings kuralıyla aynı kapsam)
    for (const [d, kind] of dirs) if (destroy ? anc(gs, d) : eq(gs, d)) return kind;
  }
  return null;
}

/** Yol → mutlak bileşen biçimleri (brace açılımı, tilde, cwd, jokersiz önek realpath'i); açılım sınırı aşılırsa null. */
function pathForms(t: string, ctx: GuardCtx): string[][] | null {
  const forms: string[][] = [];
  const alts = braceExpand(seqLoose(t));
  if (braceCapped(alts)) return null;
  for (const raw of alts) {
    const alt = expand(raw); // kabuk sırası: önce brace, sonra her sözcükte tilde (`{~/.claude/settings.json,x}`)
    const abs = resolve(ctx.cwd ?? ".", alt).replace(/\\/g, "/");
    forms.push(segsOf(abs));
    const parts = abs.split("/");
    const k = parts.findIndex((s) => /[*?[]/.test(s));
    if (k > 0) forms.push([...segsOf(real(parts.slice(0, k).join("/") + "/")), ...parts.slice(k).filter(Boolean)]);
    else if (k < 0) forms.push(segsOf(real(abs)));
  }
  return forms;
}

/** null = serbest, string = ret nedeni. `kbDir` null ise (çözülemedi) `mode.json` adlı her yazma reddedilir. */
export function checkWorkerMode(tool: string, input: Record<string, unknown> | undefined, kbDir: string | null, ctx: GuardCtx = {}): string | null {
  memo = new Map();
  pathChecks = 0;
  // K1: girdi ham kalır (realpath/lstat/readlink ham adla: Linux/NTFS/harf duyarlı APFS'te ſx ≠ sx); APFS katlaması yalnız
  // karşılaştırmalarda: norm, globHits, segMatches, `.claude` / WRITE_TOOL / MODE_CMD / SHELL_C eşleşmeleri
  try { return check(tool, input, kbDir, ctx); } catch (e) { if (e instanceof PathTooDeep) return PATH_TOO_DEEP_WHY; throw e; } finally { memo = null; }
}
function check(tool: string, input: Record<string, unknown> | undefined, kbDir: string | null, ctx: GuardCtx): string | null {
  if (tool === "Bash") return checkBash(typeof input?.command === "string" ? input.command : "", kbDir, ctx, 0);
  if (!MODE_GUARD_TOOLS.includes(tool)) return null;
  if (READ_TOOLS.includes(tool)) return checkReadTool(tool, input, ctx);
  const f = input?.file_path ?? input?.notebook_path;
  if (typeof f !== "string") return null;
  const hit = protectedPath(f, kbDir, ctx);
  return hit ? `${WHY} (${hit}: ${f})` : null;
}
