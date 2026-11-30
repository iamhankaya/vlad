/** F-vlad-324: çalışan `git push` doğrulaması (saf). Katı tam-komut kalıbı: kabuk ayrıştırma yok, `git` ve `push` birlikte geçen her komut ya kalıba tam uyar ya reddedilir. */
const PUSH_SUB = String.raw`(?:send-pack|http-push|remote-[A-Za-z0-9_+.-]+)(?:$|[^\w.-])`;
const PUSH_FAMILY = new RegExp(String.raw`(?:^|[\s;&|(){}\`])(?:\S*/)?[Gg][Ii][Tt](?:\s+(?:-[cC]\s+\S+|--(?:git-dir|work-tree|namespace|exec-path|super-prefix|config-env|attr-source)\s+\S+|-[A-Za-z-]\S*))*\s+${PUSH_SUB}`);
const PUSH_FAMILY_BIN = new RegExp(String.raw`(?:^|[\s;&|(){}\`/])[Gg][Ii][Tt]-${PUSH_SUB}`); // git-send-pack, /usr/lib/git-core/git-http-push
const ALLOWED = /^(?:cd [^\s;&|$`"'()<>*?{}\\]+ && )?git (?:push(?: -u| --set-upstream)?|send-pack) origin vlad\/(T\d{8}-\d+)(?: 2>&1)?$/;

/** null = serbest, string = ret nedeni. shortcut: "git" ve "push" kelimeleri birlikte geçen her komut (commit mesajı dahil) reddedilir; çalışan `git commit -F <dosya>` kullanır. */
export function checkWorkerPush(command: string, ownId: string | null): string | null {
  const c = command.replace(/\\\r?\n/g, "").trim(); // satır devamı: bash birleştirir
  // `p\ush`, `pu""sh`, `g'it'` kelime olarak aranır. T20261130-01: `push-guard` (dizin/dosya/ileti adı: `git add native/push-guard/…`, `git commit -m "fix: push-guard"`) push sözcüğü değildir; `git push-guard` git alt komutu da değil. `\bpush\b` tireyi sınır sayıp bunları yakalıyordu
  const bare = c.replace(/["'\\]/g, "").replace(/\bpush-guard\b/gi, "pg").replace(/\bhttp-push\b/g, "hp"); // F-vlad-425: `http-push.c` yol adı push sözcüğü değil; gerçek `git http-push` PUSH_FAMILY ile ayrıca yakalanır
  // F-vlad-425: `git send-pack`/`http-push`/`remote-<yardımcı>` da push'tur ama "push" sözcüğü geçmez. Yalnız git alt komutu konumunda (global seçenekler atlanarak) aranır: `git log -- send-pack.c`, `git commit -m "send-pack notu"` geçer. Tırnak içi boşluklar `_` yapılır (`-c "a b"` tek belirteç)
  const spq = c.replace(/"[^"]*"|'[^']*'/g, (m) => m.replace(/\s/g, "_")).replace(/["'\\]/g, "");
  const pushLike = PUSH_FAMILY.test(spq) || PUSH_FAMILY_BIN.test(spq);
  if (!pushLike && (!/\bgit\b/i.test(bare) || !/\bpush\b/i.test(bare))) return null; // F-vlad-405: büyük/küçük harf duyarsız (macOS/Windows'ta `GIT push` git'i çalıştırır; ALLOWED küçük harf kalır → ret). shortcut: değişken/ikame ile kurulan "push" (git $(echo pu)sh) kelime olarak görünmez; hook yanında glob deny katmanı kalır
  const m = ALLOWED.exec(c);
  if (!m) return "çalışan push reddedildi: komut tam kalıba uymuyor (izinli: [cd <dizin> && ]git push [-u] origin vlad/<kendi-id> [2>&1]; commit mesajında git+push geçiyorsa `git commit -F <dosya>`)";
  if (ownId !== null && m[1] !== ownId) return "çalışan push reddedildi: yalnız kendi vlad/<id> dalı";
  return null;
}
