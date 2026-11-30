/** F-vlad-324: çalışan `git push` doğrulaması (saf). Katı tam-komut kalıbı: kabuk ayrıştırma yok, `git` ve `push` birlikte geçen her komut ya kalıba tam uyar ya reddedilir. */
// F-vlad-425: `git send-pack`/`http-push`/`remote-<yardımcı>` push sözcüğü geçmeden gönderir. Regex yerine sözcük döngüsü (K1 P1: seçenek dalları örtüşen regex üstel geri izleme yapıyordu).
/** Genel boyut sınırı (tur 2, kullanıcı kararı): çalışanda bundan uzun Bash komutu ayrıştırılmadan reddedilir (push-guard-hook.ts; ana VLAD oturumu kancanın `worker` koşulu dışında kalır). 16 KB: gerçek komutlar ≪ 4 KB; uzun içerik dosyaya yazılıp betik olarak çalıştırılır; doğrusal ayrıştırıcıların en kötü girdisi sınırın altında 1 sn'yi geçmez. */
export const MAX_WORKER_CMD = 16384;
export const CMD_TOO_LONG = "komut çok uzun (en çok 16384 karakter); dosyaya yazıp betik olarak çalıştır";
const WORK_LIMIT = 600_000;
let work = 0;
const LONG_ARG = new Set(["--git-dir", "--work-tree", "--namespace", "--super-prefix", "--config-env", "--attr-source"]); // `--exec-path` ayrı argüman almaz (yalnız `=`li biçim)
/** `$'…'` (ANSI-C) içeriğini çözüp `'…'` olarak yazar: `bash -c $'git\tsend-pack'`, `$'git\x20send-pack'`. Çözülmüş `'` atılır (tırnağı bozmasın). */
const ANSI_C = /\$'((?:[^'\\]|\\[\s\S])*)'/g;
function decodeAnsiC(body: string): string {
  let o = ""; let i = 0;
  while (i < body.length) {
    const ch = body[i];
    if (ch !== "\\" || i + 1 >= body.length) { o += ch; i++; continue; }
    const n = body[i + 1]; i += 2;
    if (n === "n") o += "\n"; else if (n === "t") o += "\t"; else if (n === "r") o += "\r"; else if (n === "v") o += "\v"; else if (n === "f") o += "\f";
    else if (n === "x" || n === "u" || n === "U") {
      const max = n === "x" ? 2 : n === "u" ? 4 : 8; let h = "";
      while (h.length < max && i < body.length && /[0-9A-Fa-f]/.test(body[i])) h += body[i++];
      const cp = h === "" ? NaN : parseInt(h, 16);
      if (cp <= 0x10ffff) o += String.fromCodePoint(cp);
    } else if (n >= "0" && n <= "7") {
      let d = n; while (d.length < 3 && i < body.length && body[i] >= "0" && body[i] <= "7") d += body[i++];
      o += String.fromCharCode(parseInt(d, 8));
    } else o += n;
  }
  return o.replace(/'/g, "");
}
const lowerAscii = (s: string) => s.replace(/[A-Z]/g, (ch) => ch.toLowerCase());
const isFamily = (x: string) => { const t = lowerAscii(x); return t === "send-pack" || t === "http-push" || (t.startsWith("remote-") && t.length > 7 && /^[A-Za-z0-9_+.-]+$/.test(t.slice(7))); }; // harf duyarsız: APFS'te `git Send-Pack` git-send-pack'i bulur
/** Kabuk benzeri sözcükleme: `\x` kaçışı, `$(…)`/ters tırnak tek sözcük, `;&|(){}` ayrı sözcük; group=true tırnak içini tek sözcükte tutar, false tırnak karakterini siler. */
function tokenize(s: string, group: boolean): string[] {
  const out: string[] = []; let cur = ""; let has = false; let i = 0;
  const flush = () => { if (has) out.push(cur); cur = ""; has = false; };
  while (i < s.length) {
    const ch = s[i];
    if (ch === "\\") { if (i + 1 < s.length) { cur += s[i + 1]; has = true; } i += 2; continue; }
    if (ch === "$" && (s[i + 1] === "'" || s[i + 1] === '"')) { i++; continue; } // ANSI-C/yerelleştirilmiş tırnak: `$'/my dir'`
    if (ch === '"' || ch === "'") { if (group) { const end = s.indexOf(ch, i + 1); const e = end < 0 ? s.length : end; cur += s.slice(i + 1, e); has = true; i = e + 1; } else i++; continue; }
    if (ch === "$" && s[i + 1] === "(") { let d = 0; let j = i + 1; for (; j < s.length; j++) { const q = s[j]; if (q === "'" || q === '"') { const e = s.indexOf(q, j + 1); if (e < 0) break; j = e; } else if (q === "\\") j++; else if (q === "(") d++; else if (q === ")" && --d === 0) break; } cur += s.slice(i, j + 1); has = true; i = j + 1; continue; }
    if (ch === "`") { const end = s.indexOf("`", i + 1); const e = end < 0 ? s.length - 1 : end; cur += s.slice(i, e + 1); has = true; i = e + 1; continue; }
    if (/\s/.test(ch)) { flush(); i++; continue; }
    if (ch === "&" && (cur.endsWith(">") || cur.endsWith("<"))) { cur += ch; i++; continue; } // 2>&1
    if (";&|(){}".includes(ch)) { flush(); out.push(ch); i++; continue; }
    cur += ch; has = true; i++;
  }
  flush();
  return out;
}
/** 0 yönlendirme değil, 1 tek sözcük (`>/dev/null`, `2>&1`), 2 sonraki sözcüğü de tüketir (`> f`). */
const redirect = (o: string) => { const r = o.replace(/^[0-9]+/, ""); return r.startsWith(">") || r.startsWith("<") ? (r.replace(/^[<>&]+/, "") === "" ? 2 : 1) : 0; };
/** Yürütülebilir adı: son `/` ya da `\` sonrası, ASCII küçük harf, `.exe` atılmış (K3: `"C:\Program Files\Git\cmd\git.exe"`). */
const binOf = (tok: string) => { const n = lowerAscii(tok.slice(Math.max(tok.lastIndexOf("/"), tok.lastIndexOf("\\")) + 1)); return n.endsWith(".exe") ? n.slice(0, -4) : n; };
/** Gönderimi etkileyen ya da komut çalıştıran anahtarlar (takma ad, URL yeniden yazımı, uzak/pushurl, içe alma, kimlik yardımcısı, sayfalayıcı, ssh/editör/kanca/süzgeç komutları). */
const PUSH_KEY = /^(?:alias|url|remote|include|includeif|credential|pager|filter|diff|merge|gpg)\.|^core\.(?:pager|sshcommand|editor|fsmonitor|hookspath|gitproxy|askpass)|^sequence\.editor|^interactive\.difffilter/;
/** `rename-section` hedefi olursa yukarıdaki anahtarları üreten bölümler. */
const PUSH_SECTION = /^(?:alias|url|remote|include|includeif|credential|pager|filter|diff|merge|gpg|core|sequence|interactive)(?:\.|$)/;
const DYN = /[$`*?[]/;
/**
 * T20261130-03 R2: `git config` değeri hangi kapsamda taranır — 0: hafif (aile adı + değerin kendi içi; `git <değer>` dinamik alt komut sayılmaz →
 * `git config x "$(git config y)"` yanlış pozitifi yok), 1: tam (eski davranış), 2: ret.
 * Tam: herhangi bir sözcük PUSH_KEY ile başlıyorsa ya da son konumsal sözcük DIŞINDA dinamik/joker konumsal varsa (anahtar konumu; değer alan
 * `-t`/önekli `--typ` seçenekleri konumu kaydırsa da yakalanır; tek dinamik sözcük sözcük bölünmesiyle anahtar+değer olabilir).
 * Ret: `rename-section` hedefi gönderim bölümü ya da dinamik (`git config x.sp send-pack-benzeri && git config --rename-section x alias`).
 */
function configScope(t: string[], from: number, sep: (x: string) => boolean): 0 | 1 | 2 {
  let end = from;
  while (end < t.length && !sep(t[end]) && binOf(t[end]) !== "git") end++; // sonraki `git` kendi turunda taranır → doğrusal
  const pos: string[] = [];
  let rename = false, full = false, opts = true, dynWords = 0, lastPosDyn = false;
  for (let k = from; k < end; k++) {
    const a = t[k], l = lowerAscii(a);
    if (PUSH_KEY.test(l)) full = true;
    if (l === "rename-section" || (l.length >= 5 && "--rename-section".startsWith(l))) rename = true; // parse-options tekil önek kabul eder (`--ren`)
    const r = redirect(a);
    if (r === 2) { k++; continue; } // yönlendirme hedefi argv'ye girmez
    if (r === 1) continue;
    if (DYN.test(a)) dynWords++; // seçenek, seçenek argümanı ya da konumsal: sözcük bölünmesi konumu kaydırabilir
    if (opts && a === "--") { opts = false; continue; }
    if (opts && cfgValOpt(a)) { if (k + 1 < end && DYN.test(t[k + 1]!)) dynWords++; k++; continue; } // değer alan seçeneğin argümanı anahtar değildir (`-f x`, `--typ path`)
    if (opts && a.startsWith("-")) continue;
    pos.push(a);
    lastPosDyn = DYN.test(a);
  }
  if (rename && pos.some((p) => p !== "rename-section" && (PUSH_SECTION.test(lowerAscii(p)) || DYN.test(p)))) return 2;
  if (full) return 1;
  // tur 2: hafif kapsam yalnız anahtar konumu (fiil sonrası ilk konumsal) statikse ve tek dinamik sözcük son konumsal (değer) ise
  const ki = pos.length > 0 && CFG_SUB.has(pos[0]!) ? 1 : 0;
  if (ki < pos.length && DYN.test(pos[ki]!)) return 1;
  if (dynWords > (lastPosDyn ? 1 : 0)) return 1;
  return 0;
}
/** `git config` fiilleri (git ≥ 2.46): anahtar konumu bunlardan sonraki ilk konumsaldır. */
const CFG_SUB = new Set(["set", "get", "unset", "list", "edit", "rename-section", "remove-section", "get-color", "get-colorbool", "get-regexp", "get-urlmatch"]);
/**
 * Sonraki sözcüğü değer olarak alan seçenek. Uzun: `--file|type|default|comment|blob|value|url` ve parse-options öneki (tek harf dahil: `--t`, `--c`; `=` yoksa).
 * Kısa: `-f`/`-t` ya da değer almayan bayrak demetinin sonunda (`-zt`, `-lf`); `-tpath`/`-fx` yapışık değerdir, sonraki sözcüğü almaz.
 */
function cfgValOpt(a: string): boolean {
  if (/^-[a-eg-su-zA-Z]*[ft]$/.test(a)) return true;
  if (!a.startsWith("--") || a.includes("=") || a.length < 3) return false;
  const p = lowerAscii(a.slice(2));
  return ["file", "type", "default", "comment", "blob", "value", "url"].some((n) => n.startsWith(p));
}
function scanTokens(t: string[], depth: number): boolean {
  const hasXargs = t.some((x) => binOf(x) === "xargs");
  for (let i = 0; i < t.length; i++) {
    const tok = t[i];
    if (tok.startsWith("$(") || tok.startsWith("`")) {
      const inner = tok.startsWith("`") ? tok.slice(1, tok.endsWith("`") && tok.length > 1 ? -1 : undefined) : tok.slice(2, tok.endsWith(")") ? -1 : undefined);
      if (depth < 8 && scanText(inner, depth + 1)) return true; // `$(git --exec-path)/git-send-pack` için ad denetimine de düşer
    }
    const eq = tok.indexOf("=");
    if (eq > 0 && /^[A-Za-z_][A-Za-z0-9_.]*$/.test(tok.slice(0, eq)) && isFamily(tok.slice(eq + 1))) return true; // `X=send-pack git --config-env=…`, `GIT_CONFIG_VALUE_0=send-pack`, `x=http-push; git ${x#http-}`
    const bin = binOf(tok);
    if (bin.startsWith("git-") && isFamily(bin.slice(4))) return true; // git-send-pack, /usr/lib/git-core/git-http-push
    if (bin !== "git") continue;
    let j = i + 1;
    for (; j < t.length; j++) {
      const o = t[j];
      if (o === "{") continue; // `git {send-pack,} …` süslü genişleme
      if (o === "-c" || o === "-C") {
        const v = t[j + 1];
        if (o === "-c" && v !== undefined && lowerAscii(v).startsWith("alias.") && v.includes("=") && depth < 8) {
          const val = v.slice(v.indexOf("=") + 1); // alias değeri aile adı ya da `!git send-pack …` kabuk takma adı
          if (scanText("git " + val, depth + 1) || scanText(val.startsWith("!") ? val.slice(1) : val, depth + 1)) return true;
        }
        j++; continue;
      }
      if (LONG_ARG.has(o)) { j++; continue; }
      if (o.startsWith("-")) continue;
      const r = redirect(o);
      if (r === 2) { j++; continue; }
      if (r === 1) continue;
      break;
    }
    const sep = (x: string) => x.length === 1 && ";&|(){}".includes(x);
    if (j >= t.length || sep(t[j])) { if (hasXargs) return true; continue; } // `echo send-pack … | xargs git`: alt komut girdiden gelir
    if (isFamily(t[j].split(/[<>,]/)[0].replace(/\.[eE][xX][eE]$/, ""))) return true; // `git send-pack>o`, `git {send-pack,}`, `git send-pack.exe`
    if (t[j].startsWith("$") || t[j].startsWith("`")) return true; // dinamik alt komut (`git $(echo send-pack)`, `git $c`): ret
    if (t[j] === "config" && depth < 8) { // `git config alias.sp send-pack` / `'!git send-pack …'`: takma ad kurmak sonraki çağrıyı gizler
      const scope = configScope(t, j + 1, sep);
      if (scope === 2) return true;
      // K1 (tur 2): sonraki `git` sözcüğüne kadar (o kendi turunda taranır) → toplam iş doğrusal
      for (let k = j + 1; k < t.length && !sep(t[k]) && binOf(t[k]) !== "git"; k++) {
        let v = t[k]; if (lowerAscii(v).startsWith("alias.") && v.includes("=")) v = v.slice(v.indexOf("=") + 1);
        const val = v.startsWith("!") ? v.slice(1) : v;
        if (isFamily(val) || (scope === 1 && scanText("git " + val, depth + 1)) || scanText(val, depth + 1)) return true;
      }
    }
  }
  return false;
}
/** Sözcükleme hem tırnak gruplayarak (`-c "a b"`) hem tırnak silerek (`bash -c 'git send-pack …'`) yapılır; `${IFS}` boşluk sayılır. */
function scanText(text: string, depth: number): boolean {
  work += text.length;
  if (work > WORK_LIMIT) return true; // iş bütçesi aşıldı (iç içe ikame/takma ad patlaması): fail-closed ret
  const s = text.replace(ANSI_C, (_m, b: string) => `'${decodeAnsiC(b)}'`).split("${IFS}").join(" ").split("$IFS").join(" ");
  return scanTokens(tokenize(s, true), depth) || scanTokens(tokenize(s, false), depth);
}
const ALLOWED = /^(?:cd [^\s;&|$`"'()<>*?{}\\]+ && )?git push(?: -u| --set-upstream)? origin vlad\/(T\d{8}-\d+)(?: 2>&1)?$/;

/** null = serbest, string = ret nedeni. shortcut: "git" ve "push" kelimeleri birlikte geçen her komut (commit mesajı dahil) reddedilir; çalışan `git commit -F <dosya>` kullanır. */
export function checkWorkerPush(command: string, ownId: string | null): string | null {
  const c = command.replace(/\\\r?\n/g, "").trim(); // satır devamı: bash birleştirir
  // `p\ush`, `pu""sh`, `g'it'` kelime olarak aranır. T20261130-01: `push-guard` (dizin/dosya/ileti adı: `git add native/push-guard/…`, `git commit -m "fix: push-guard"`) push sözcüğü değildir; `git push-guard` git alt komutu da değil. `\bpush\b` tireyi sınır sayıp bunları yakalıyordu
  const bare = c.replace(/["'\\]/g, "").replace(/\bpush-guard\b/gi, "pg").replace(/\bhttp-push\./g, "hp."); // F-vlad-425 (K2): yalnız `http-push.c` gibi dosya adı push sözcüğü değil; gerçek `git http-push` scanText ile ayrıca yakalanır
  work = 0;
  const pushLike = scanText(c, 0);
  if (!pushLike && (!/\bgit\b/i.test(bare) || !/\bpush\b/i.test(bare))) return null; // F-vlad-405: büyük/küçük harf duyarsız (macOS/Windows'ta `GIT push` git'i çalıştırır; ALLOWED küçük harf kalır → ret). shortcut: değişken/ikame ile kurulan "push" (git $(echo pu)sh) kelime olarak görünmez; hook yanında glob deny katmanı kalır
  const m = ALLOWED.exec(c);
  if (!m) return "çalışan push reddedildi: komut tam kalıba uymuyor (izinli: [cd <dizin> && ]git push [-u] origin vlad/<kendi-id> [2>&1]; commit mesajında git+push geçiyorsa `git commit -F <dosya>`)";
  if (ownId !== null && m[1] !== ownId) return "çalışan push reddedildi: yalnız kendi vlad/<id> dalı";
  return null;
}
