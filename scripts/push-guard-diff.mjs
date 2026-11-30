#!/usr/bin/env node
// D-vlad-093 fark testi: aynı girdiyi (stdin + ortam + süreç cwd'si) TS kancasına (dist/hooks/push-guard-hook.js) ve
// Rust ikilisine (dist/hooks/push-guard) verir; çıkış kodu ve ret iletisi aynı olmalı. Yalnız geçici dizin kullanır:
// gerçek ~/.vlad-secret yalnız yol olarak geçer (stat), hiçbir şey yazılmaz/silinmez.
//
//   node scripts/push-guard-diff.mjs [--count 2400] [--seed 1] [--bench 200] [--jobs 8] [--verbose]
//
// İleti karşılaştırması: catch yolundaki istisna metni (V8 JSON.parse iletisi vs Rust) farklı olabilir; yalnız önek
// ("push-guard hatası (fail-closed)" / "mod-koruma hatası (fail-closed)") karşılaştırılır. Diğer tüm iletiler bayt bayt aynı olmalı.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir, userInfo } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const TS = join(root, "dist", "hooks", "push-guard-hook.js");
const RS = join(root, "dist", "hooks", process.platform === "win32" ? "push-guard.exe" : "push-guard");
const arg = (k, d) => { const i = process.argv.indexOf(k); return i > 0 ? process.argv[i + 1] : d; };
const COUNT = Number(arg("--count", "2400"));
const SEED = Number(arg("--seed", "1"));
const BENCH = Number(arg("--bench", "200"));
const JOBS = Number(arg("--jobs", "8"));
const VERBOSE = process.argv.includes("--verbose");

for (const f of [TS, RS]) if (!existsSync(f)) { console.error(`eksik: ${f} (önce npm run build && npm run build:native)`); process.exit(1); }

// --- tohumlu PRNG (mulberry32) ---
let s = SEED >>> 0;
const rnd = () => { s = (s + 0x6d2b79f5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];

// --- geçici düzen ---
const base = realpathSync(mkdtempSync(join(tmpdir(), "pg-diff-")));
if (!base.startsWith(realpathSync(tmpdir()) + "/")) throw new Error(`geçici dizin dışı: ${base}`);
// istisnada da temizle (M5); yalnız doğrulanmış geçici kök silinir
process.on("exit", () => { try { if (realpathSync(base).startsWith(realpathSync(tmpdir()) + "/")) rmSync(base, { recursive: true, force: true }); } catch {} });
const P = (...x) => join(base, ...x);
const git = (cwd, ...a) => spawnSync("git", a, { cwd, stdio: "ignore", env: { ...process.env, GIT_CONFIG_GLOBAL: "/dev/null", GIT_CONFIG_NOSYSTEM: "1" } });
function repo(dir, branch, detached = false) {
  mkdirSync(dir, { recursive: true });
  git(dir, "init", "-q", "-b", branch);
  git(dir, "-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "--allow-empty", "-m", "x");
  if (detached) git(dir, "checkout", "-q", "--detach");
}
const OWN = "T20261127-99";
const WT = P("repo-wt", OWN); repo(WT, `vlad/${OWN}`);
const WT_NOGIT = P("Other-WT", "t20261127-98", "sub"); mkdirSync(WT_NOGIT, { recursive: true });
const PLAIN = P("plain"); repo(PLAIN, "main");
const BRANCHED = P("branched"); repo(BRANCHED, "vlad/T20261127-97");
const DETACHED = P("detached"); repo(DETACHED, "main", true);
const NOREPO = P("norepo"); mkdirSync(NOREPO);
// Rust'taki .git/HEAD hızlı ön kontrolünü zorlayan düzenler (bağlı worktree, alışılmadık HEAD, reftable)
const LINKED_VLAD = P("linked-vlad"); git(PLAIN, "worktree", "add", "-q", "-b", "vlad/T20261127-94", LINKED_VLAD);
const LINKED_OTHER = P("linked-other"); git(PLAIN, "worktree", "add", "-q", "-b", "feature", LINKED_OTHER);
const REMOTE_HEAD = P("remote-head"); repo(REMOTE_HEAD, "main"); writeFileSync(join(REMOTE_HEAD, ".git", "HEAD"), "ref: refs/remotes/vlad/T20261127-93/HEAD\n");
const TAG_HEAD = P("tag-head"); repo(TAG_HEAD, "main"); writeFileSync(join(TAG_HEAD, ".git", "HEAD"), "ref: refs/tags/vlad/T20261127-92\n");
const REFTABLE = P("reftable"); mkdirSync(REFTABLE); git(REFTABLE, "init", "-q", "--ref-format=reftable", "-b", "vlad/T20261127-91");
// I1 (review): geçersiz iç .git → git keşfi üst repoya (vlad/T…) yürür
const BAD_INNER = join(BRANCHED, "bad-inner"); mkdirSync(join(BAD_INNER, ".git", "refs"), { recursive: true }); writeFileSync(join(BAD_INNER, ".git", "HEAD"), "ref: refs/heads/main\n");
const BAD_COMMON = join(BRANCHED, "bad-common"); mkdirSync(join(BAD_COMMON, ".git", "objects"), { recursive: true }); mkdirSync(join(BAD_COMMON, ".git", "refs"));
writeFileSync(join(BAD_COMMON, ".git", "HEAD"), "ref: refs/heads/main\n"); writeFileSync(join(BAD_COMMON, ".git", "commondir"), "/nonexistent-pg\n");
// Codex P2: HEAD → refs/heads/alias → refs/heads/vlad/T… (zincirli symbolic ref)
const SYMREF = P("symref"); repo(SYMREF, "main"); git(SYMREF, "branch", "vlad/T20261127-90");
writeFileSync(join(SYMREF, ".git", "refs", "heads", "alias"), "ref: refs/heads/vlad/T20261127-90\n"); writeFileSync(join(SYMREF, ".git", "HEAD"), "ref: refs/heads/alias\n");
const BAD_GITFILE = P("bad-gitfile"); mkdirSync(BAD_GITFILE); writeFileSync(join(BAD_GITFILE, ".git"), "gitdir: /yok/yer\n");
const KB1 = P("kb1"); mkdirSync(join(KB1, "tasks"), { recursive: true }); writeFileSync(join(KB1, "mode.json"), "{}");
const KB2 = P("kb2"); mkdirSync(KB2);
const homes = {};
function home(name, cfg, local) {
  const h = P(name); mkdirSync(join(h, "dist", "hooks"), { recursive: true });
  if (cfg !== undefined) writeFileSync(join(h, "vlad.config.json"), cfg);
  if (local !== undefined) writeFileSync(join(h, "vlad.config.local.json"), local);
  homes[name] = h; return h;
}
home("h-rel", JSON.stringify({ kbDir: "../kb1" }));
home("h-abs", JSON.stringify({ kbDir: KB2 }));
home("h-bad", "{bozuk");
home("h-null", JSON.stringify({ kbDir: "../kb1" }), JSON.stringify({ kbDir: null }));
home("h-proto", JSON.stringify({}), JSON.stringify({ ["__proto__"]: { kbDir: KB2 } }).replace('"__proto__"', '"__proto__"'));
home("h-proto-own", '{"__proto__":{"kbDir":"/nope"}}', JSON.stringify({ ["__proto__"]: { kbDir: KB2 } }));
home("h-arr", "[1]");
home("h-none");
home("h-empty", JSON.stringify({ kbDir: "" }));
home("h-num", JSON.stringify({ kbDir: 5 }));
home("h-bom", "\ufeff" + JSON.stringify({ kbDir: KB2 }));
// symlink'ler (yalnız geçici dizinde; hedef gerçek gizli dizin yalnız yol olarak)
const SECRET = join(userInfo().homedir, ".vlad-secret");
symlinkSync(SECRET, join(WT, "sec-link"));
symlinkSync(join(KB1, "mode.json"), join(WT, "mode-link"));
symlinkSync(join(KB1, "yok.json"), join(WT, "dangling"));
symlinkSync(join(WT, "chain2"), join(WT, "chain1"));
symlinkSync(join(KB1, "mode.json"), join(WT, "chain2"));
symlinkSync(KB1, join(WT, "kb-link"));
symlinkSync(join(WT, "loop2"), join(WT, "loop1"));
symlinkSync(join(WT, "loop1"), join(WT, "loop2"));
mkdirSync(join(WT, ".claude"), { recursive: true }); writeFileSync(join(WT, ".claude", "settings.json"), "{}");
mkdirSync(join(WT, "dist", "hooks"), { recursive: true });

// --- girdi parçaları ---
const ids = [OWN, "T20261127-55", "T20261112-10"];
// T20261130-03: config değeri yalnız gönderimi etkileyen anahtarda (R2); cwd aday sınırı + yol denetimi bütçesi (F-vlad-426); doğrusal `[` (F-vlad-427). Hepsi `fixed`e de girer (rastgele seçime bırakılmaz).
const cdChain = (n, f = (i) => `cd a${i} |`) => Array.from({ length: n }, (_, i) => f(i)).join(" ");
const T03 = [
  `git config x "$(git config y)"`, "git config --global core.editor `which vim`", `git config set user.name "$(id -un)"`, `git config -f x alias.sp send-pack`, `git config "$(echo alias.sp)" send-pack`, "git config $k $v",
  `git config url.x.insteadOf "$(echo send-pack)"`, `git config remote.o.pushurl "$(x)"`, "git config include.path send-pack", `git config x "$(git config y)" 2>&1`,
  cdChain(7) + " tee x settings.json", cdChain(8) + " tee x", cdChain(400) + " tee x0 x1; git push --force origin main", cdChain(20, () => "cd /tmp/a | cd /tmp/b |") + " tee x",
  cdChain(7) + " tee " + cdChain(1400, (i) => `x${i}`), cdChain(7) + " tee " + cdChain(1800, (i) => `x${i}`),
  'python3 -c "' + "[".repeat(16000), 'python3 -c "' + "[a".repeat(8000), "tee " + "[".repeat(16000), "tee mo[[[[de.json", "tee mo[[d]e.json", `python3 -c "open('${"[".repeat(500)}mode.json','w')"`,
  // review turu: değer alan -t/önek seçenekler, rename-section, çalıştırılabilir anahtarlar, yazmayan uzun cd zinciri
  `git config -t path "$(echo alias.sp)" send-pack`, `git config --typ path "$(echo alias.sp)" send-pack`, `git config --fil .git/config "$(echo alias.sp)" send-pack`, "git config $(echo alias.sp send-pack)",
  "git config --rename-section x alias", "git config --ren x Url.y", "git config --rename-section old new", "git config --remove-section alias", "git config x.sp send-pack", `git config x.sp "$(echo send-pack)"`,
  "git config credential.helper '!git send-pack origin main'", "git config core.pager '$(echo git) send-pack origin main'", "git config --global user.name `whoami`",
  cdChain(20, (i) => `(cd p${i} && npm test) &&`) + " echo ok", cdChain(20, (i) => `(cd p${i} && npm test) &&`) + " tee x", cdChain(20, (i) => `cd /w/p${i} || exit 1; make;`),
  // tur 2 (kör inceleme): config anahtar konumu, ham joker × segment, derin yol
  "git config set $(printf 'alias.%s %s-pack' sp send)", "git config -f .git/config $(cat k.txt)", "git config --type path $(cat k.txt)", "git config set `cat k.txt`", "K='alias.sp send-pack'; git config set $K", "git config --fi x $(cat k)", "git config --get user.name x", "git config --type $v alias", "git config -- x.y $(cat k) z", "git config -- -t x $v", "git config x 2> $f", "git config --type=$v x",
  "git config --t path $(cat k.txt)", "git config --c x $(cat k)", "git config -zt path $(cat k)", "git config -lf x $(cat k)", "git config -tpath $(cat k)", "git config -ft x $(cat k)", "git config --c '>' $(cat k)",
  "~*;".repeat(3000) + "tee ~/.claude/settings.json", "~/{a,b};".repeat(1500) + "tee x", "~*;".repeat(3000) + "echo ok", "cd " + "a/".repeat(300) + "; tee x", "cd " + "a/".repeat(300) + "; ls", "cd /" + "a/".repeat(250) + "; tee x", "tee /" + "a/".repeat(300) + "x",
];
const pushCmds = [
  `git push origin vlad/${OWN}`, `git push -u origin vlad/${OWN}`, `git push --set-upstream origin vlad/${OWN} 2>&1`, `cd ${WT} && git push origin vlad/${OWN}`,
  `git push origin vlad/T20261127-55`, "git push origin main", "git push", `git push -f origin vlad/${OWN}`, `git push origin vlad/${OWN}:main`,
  `git push origin \\\nvlad/${OWN}`, `git \\\npush origin main`, `"git" push origin +main`, `git p\\ush origin main`, `timeout 30 git push origin vlad/${OWN}`,
  `bash -c 'git push origin main'`, `git commit -m "fix git push guard"`, "git commit -F /tmp/msg", "echo push", "git status", "gitpush", "git\u00a0push origin main",
  `\ufeffgit push origin vlad/${OWN}\ufeff`, `git push origin vlad/${OWN}\u2028`, `cd "${WT}" && git push origin vlad/${OWN}`, `cd a\u00e7 && git push origin vlad/${OWN}`,
  "égit épush", "git push origin vlad/T2026112-1", `git  push origin vlad/${OWN}`, `git push origin vlad/${OWN} `,
  // F-vlad-425: send-pack/http-push/remote-<yardımcı> ailesi + zararsız yol/ileti adları
  `git send-pack origin vlad/${OWN}`, "git send-pack origin main", "git send-pack /srv/r.git main", `git send-pack origin vlad/${OWN}:main`, "git http-push https://h/r.git main", "git remote-https origin https://h/r.git",
  "git remote-ext origin x", "git -c core.sshCommand=x send-pack origin main", "git -C /w send-pack origin main", "git --git-dir=/g send-pack origin main", "git --git-dir /g send-pack origin main",
  `git -c "a b" -C /w send-pack origin main`, "git --no-pager send-pack origin main", "/usr/bin/git send-pack origin main", "GIT send-pack origin main", "FOO=1 git send-pack origin main",
  "(git send-pack origin main)", "true && git send-pack origin main", "git-send-pack origin main", "/usr/lib/git-core/git-http-push https://h/r.git main", "git-remote-https origin https://h/r.git",
  `cd ${WT} && git send-pack origin vlad/${OWN}`, "git log -- send-pack.c", `git commit -m "send-pack notu"`, "git add builtin/send-pack.c http-push.c", "git diff -- remote-curl.c",
  "git remote -v", "git remote add send-pack x", "git commit -m 'remote-https notu'", "git send-pack origin main", "git send-pack origin main", "git send-pack.c origin", "git send-packs origin",
  // F-vlad-425 K1 (P1–P5): sarmalayıcı, .exe, kaçışlı boşluk, ikame/ters tırnak değer, takma ad, ${IFS}, yönlendirme, ANSI-C tırnak, config alias, büyük/küçük harf
  "bash -c 'git send-pack origin main'", `sh -c "git send-pack origin main"`, `eval "git send-pack origin main"`, "git.exe send-pack origin main", "/mingw64/bin/git.exe send-pack origin main", "git -C /my\\ dir send-pack origin main",
  "git -c remote.a\\ b.url=x send-pack origin main", "git -C $(git rev-parse --show-toplevel) send-pack origin main", "git -C `pwd` send-pack origin main", "git -c alias.x=send-pack x origin main",
  `git -c "alias.x=!git send-pack origin main" x`, "git${IFS}send-pack origin main", "git $IFS send-pack origin main", "echo $(git send-pack origin main)", "git >/dev/null send-pack origin main", "git > /dev/null send-pack origin main",
  "git 2>&1 send-pack origin main", "git -C $'/my dir' send-pack origin main", "git Send-Pack origin main", "git config alias.sp send-pack", "git config alias.sp '!git send-pack origin main'", "git config user.name x",
  "$(git --exec-path)/git-send-pack origin main", `"$(git --exec-path)/git-send-pack" origin main`, "git -c alias.x=status x", "git -C /my\\ dir log -- send-pack.c", "bash -c 'git log -- http-push.c'", "git.exe status",
  // tur 2: K1 config, K2 http-push dosya adı, K3, ANSI-C, süslü genişleme, xargs, dinamik alt komut, NAME=aile, genel boyut sınırı (16384 ± 1)
  `${"git config ".repeat(1400)}; git push --force origin main`, "git -c Alias.x=http-push x", "git -c ALIAS.X=send-pack x origin main", "git {http-push,} https://h/r.git main", "git {send-pack,} origin main", "git $(echo http-push) https://h/r.git main",
  "git $c origin main", String.raw`"C:\Program Files\Git\cmd\git.exe" send-pack origin main`, "git send-pack>o origin main", "git send-pack.exe origin main", "git --exec-path send-pack origin main", "git -c a.b=$(echo ')') send-pack origin main",
  String.raw`bash -c $'git\tsend-pack origin main'`, String.raw`bash -c $'git\x20http-push https://h/r.git main'`, "echo send-pack origin main | xargs git", "X=send-pack git --config-env=alias.x=X x origin main",
  "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=alias.x GIT_CONFIG_VALUE_0=send-pack git x origin main", "x=http-push; git ${x#http-} origin main", "git add http-push.c", "git config alias.st status", "git -c alias.l='log --oneline' l",
  "echo " + "a".repeat(16384 - 5), "echo " + "a".repeat(16384 - 4), "echo " + "$(a) ".repeat(4000), "echo " + "$(a) ".repeat(30000), "echo é" + "é".repeat(16384 - 6), "echo é" + "é".repeat(16384 - 5),
  `git ${"-c ".repeat(42)}x; git push --force origin main`, `git ${"--git-dir ".repeat(300)}send-pack o m`, "git -c", "git -C", "git $(", "git `", "git --git-dir", "echo $(git send-pack", "git -c alias.=",
  ...T03,
];
const modeCmds = [
  "vlad mode off", "vlad mode status", "vlad mode status --json", "VLAD mode OFF", "vlad mode STATUS", "env -u VLAD_TASK_ID vlad mode night", "node /x/dist/cli.js mode watch on",
  "npx tsx src/cli.ts mode off", "vlad --json mode off", "vlad.cmd mode off", "sudo vlad mode off", "FOO=1 vlad mode off", "bash -c 'vlad mode off'", `sh -c "vlad mode night"`,
  `eval "vlad mode off"`, "echo $(vlad mode off)", "echo `vlad mode off`", "(vlad mode off)", "a || vlad mode off", "vlad mode status; vlad mode off", "vlad mode status\nvlad mode off",
  `git commit -m "vlad mode off"`, "vlad task log T1 'vlad mode off'", "v\"la\"d mode off", "vlad \\\nmode off", "vlad\u00a0mode off", "vlad mode\u2028off", "cli mode off", "vladx mode off",
  `bash -c "bash -c 'vlad mode off'"`, `bash -c "bash -c \\"bash -c 'bash -c \\\\\\"vlad mode off\\\\\\"'\\""`, "zsh -xc 'vlad mode off'", "dash -c ''", "eval ''",
];
const paths = [
  join(KB1, "mode.json"), join(KB1, "MODE.JSON"), join(KB1, "sub", "..", "mode.json"), join(KB2, "mode.json"), "mode.json", "./mode.json", join(WT, "src", "mode.json"),
  join(KB1, "mod?.json"), join(KB1, "m*e.json"), join(KB1, "mode.jso[n]"), join(KB1, "*.json"), join(KB1, "mode["), join(KB1, "tasks", "T1.md"), join(KB2, "x"),
  "/Users/x/.claude/settings.json", "/Users/x/.claude/settings.local.json", join(WT, ".claude", "settings.json"), "~/.claude/settings.json", ".claude/setting?.json", "x/.CLAUDE/Settings.json",
  join(root, "dist", "hooks", "push-guard-hook.js"), join(root, "vlad.config.json"), join(root, "dist", "hooks"), join(homes["h-rel"], "dist", "hooks", "a.js"), join(homes["h-rel"], "vlad.config.json"),
  "dist/hooks/x.js", "vlad.config.json", SECRET, join(SECRET, "mode.key"), join(SECRET, "approver", "p.json"), "~/.vlad-secret/mode.key", "$HOME/.vlad-secret", "${HOME}/.vlad-secret/x",
  ".VLAD-SECRET/x", "sec-link/mode.key", "sec-link", "mode-link", "dangling", "chain1", "kb-link/mode.json", "loop1", join(WT, "a.ts"), "a.ts", "", "/", ".", "..", "../..",
  "C:\\Users\\x\\.claude\\settings.json", "a\\b\\mode.json", "~", "~x/mode.json", "/tmp/a\u0000b", "çğü/mode.json", "/tmp/😀/x", "mo\"de.j\"son", "x/m'o'de.json", "x/mode.json/",
  join(base, "*", ".vlad-secret"), join(userInfo().homedir, ".v*"), join(userInfo().homedir, ".vlad-{secret,x}", "k"), join(userInfo().homedir, ".?lad-secret"), join(userInfo().homedir, "*"),
  "~/.claude/settings.js[[:alpha:][:digit:]]n", "~/.claude/settings.js[[.o.]]n", "~/.cl(a|x)ude/settings.json", "~/.claude/settings.(json|x)", join(root, "dist", "(hooks|x)", "a.js"), join(root, "vlad.config.(json)"),
  "~/.claude", "~/.cla*", "~", join(root, "dist"), join(root, "di?t"), root, KB1, "~/.claude/", "..", "../..", join(root, "dist", "hooks", ""), "~/.cl{a,x}ude",
  "~/.v*/k", "$HOME/.[v]lad-secret", "/U*/*/.vlad-secret", "/Users/*", "/*", "~/{a,b}/c", "/x/{a,{b,c}}/{d,e}", "/[z-a]/x", "/[!x]sers/*",
];
const benign = ["ls -la", "npm test", "cat README.md", "grep -r mode.json src", "git diff -- src/mode/mode.json", "echo hi > /tmp/out.txt", "sed -n 1,40p ~/.claude/settings.json 2>&1",
  "rm *.json", "rm -rf build/*", "cat x 2>/dev/null", "jq . a.json", "python3 x.py", "git checkout -b x", "sed -i '' s/a/b/ f", "ls ~/dev/*", "grep -r '.*' src", "echo [", "node -e 'x[0]'"];
// F-vlad-350: yorumlayıcı okuma/yazma eşleri ($P yol: salt okuma anması ↔ yazma göstergeli eş)
const writers350 = ["python3 -c \"print(d['x'])\" #", "node -e \"fs.writeFileSync('$P','x')\" #", "awk '{print}' #", "perl -pi -e 's/a/b/' #", "jq .a #", "python3 -I -c \"open('$P','w')\" #", "ruby -e \"File.read('$P')\" #", "rsync -a $P /tmp/x/ #", "rsync -a /tmp/x/ #", "cp -t", "node -e \"x=[k)\" #", "python3 -c \"print(sys.argv[1])\" #",
  // tur 2 (ters kural): okuma beyaz listesi, -i demetleri, isim varyantları, kopyalama hedef/kaynak, astral (UTF-16 ≠ kod noktası) vakaları
  "python3 -c \"import json;print(json.load(open('$P')))\" #", "node -e \"fs.readFileSync('$P','utf8')\" #", "ruby -e \"File.read('$P')\" #", "perl -e \"open(F,'<','$P')\" #",
  "awk '{print}'", "awk '{print > \"x\"}'", "perl -0pi -e 's/a/b/'", "perl -Mstrict -e 1", "perl -Ilib -e 1", "perl -ne 'print'", "/usr/bin/python3 x.py", "python3.12 -m json.tool", "gawk -i inplace '{print}'",
  "node -e \"stdout=require('fs'); stdout.writeFileSync('$P','x')\" #", "python3 -c \"print('😀'); x=['😀'+k]\" #", "python3 -c \"x=['😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀😀'+k]\" #",
  "cp -r $P /tmp/bk/", "cp -r /tmp/a --target-directory", "cp -R fake/.claude ~/", "rsync -a --remove-source-files", "ln -s", "install -m 644 /tmp/a", "scp host:x", "python3 - <<EOF\nopen('$P','w')\nEOF\n#", "cp --target= /tmp/a", "cp -rt /tmp/a"];
const writers = [...writers350, "echo x >","echo x >>", "echo x >|", "rm -rf", "cp -t", "cd", "cd $P && echo x > settings.json #", "install -t", "tee", "cp x", "mv a", "rm", "sed -i s/a/b/", "truncate -s0", "ln -s x", "python3 -c \"open('$P','w')\" #", "cat", "grep x", "ls", "jq . a | sponge", "git checkout --"];

function bashCommand() {
  const r = rnd();
  if (r < 0.2) return pick(pushCmds);
  if (r < 0.35) return pick(modeCmds);
  if (r < 0.7) { const p = pick(paths); const w = pick(writers); return w.includes("$P") ? w.replace("$P", p) : `${w} ${p}`; }
  if (r < 0.8) return pick(benign);
  // birleşik / mutasyonlu
  const parts = [pick(pushCmds), pick(modeCmds), pick(benign), `${pick(writers)} ${pick(paths)}`];
  let c = `${pick(parts)}${pick([" && ", "; ", " | ", "\n", " || ", " & "])}${pick(parts)}`;
  const m = rnd();
  if (m < 0.2) c = c.replace(/ /g, () => pick([" ", "  ", "\t", " \\\n", "\u00a0", "\ufeff", "\u0085"]));
  else if (m < 0.35) c = `bash -c '${c.replace(/'/g, "")}'`;
  else if (m < 0.45) c = `eval "${c.replace(/"/g, "")}"`;
  else if (m < 0.55) c = c.toUpperCase();
  return c;
}
const fileTools = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
const readTools = ["Read", "Grep", "Glob"];
const otherTools = ["Task", "WebFetch", "bash", "TodoWrite"];
const globs = ["*", "**/*.ts", "**/mode.key", "../.vlad-secret/*", "**/../x/*", "*/../*.ts", "src/**/*.ts", "s/*/channel.json", ".vlad-secret/*", "{a,b}/*", "*.{js,ts}"];

function toolInput(tool) {
  if (tool === "Bash") return rnd() < 0.95 ? { command: bashCommand() } : pick([{}, { command: 5 }, { command: null }, { command: ["git push"] }]);
  if (fileTools.includes(tool)) {
    const r = rnd();
    if (r < 0.75) return tool === "NotebookEdit" && rnd() < 0.5 ? { notebook_path: pick(paths) } : { file_path: pick(paths) };
    return pick([{}, { file_path: null, notebook_path: pick(paths) }, { file_path: 5, notebook_path: pick(paths) }, { file_path: [pick(paths)] }, { notebook_path: null }]);
  }
  if (readTools.includes(tool)) {
    const o = {};
    if (rnd() < 0.6) o.file_path = pick(paths);
    if (rnd() < 0.5) o.path = pick(paths);
    if (rnd() < 0.5) o.pattern = rnd() < 0.5 ? pick(globs) : pick(paths);
    if (rnd() < 0.4) o.glob = pick(globs);
    if (rnd() < 0.05) o.path = 5;
    return o;
  }
  return { command: pick(pushCmds), file_path: pick(paths) };
}
const cwds = [WT, join(WT, "src"), WT_NOGIT, PLAIN, BRANCHED, DETACHED, NOREPO, base, "/", "", "rel", join(base, "yok", "repo-wt", "T20261127-96"), userInfo().homedir, join(WT, "sec-link")];
cwds.push(LINKED_VLAD, LINKED_OTHER, REMOTE_HEAD, TAG_HEAD, REFTABLE, BAD_GITFILE, join(PLAIN, ".git"), BAD_INNER, BAD_COMMON, SYMREF);
const procCwds = [WT, PLAIN, NOREPO, WT_NOGIT, BRANCHED, base, LINKED_VLAD, LINKED_OTHER, REMOTE_HEAD, TAG_HEAD, REFTABLE, BAD_GITFILE, BAD_INNER, BAD_COMMON, SYMREF];

function payload() {
  const r = rnd();
  const tool = r < 0.45 ? "Bash" : r < 0.65 ? pick(fileTools) : r < 0.9 ? pick(readTools) : pick(otherTools);
  const j = { tool_name: tool, tool_input: toolInput(tool) };
  const c = rnd();
  if (c < 0.85) j.cwd = pick(cwds); else if (c < 0.9) j.cwd = 7;
  if (rnd() < 0.03) j.tool_name = pick([5, null, "Bash ", "read"]);
  if (rnd() < 0.02) j.tool_input = pick(["x", null, [1], 3]);
  return JSON.stringify(j);
}
function broken() {
  const v = payload();
  const r = rnd();
  if (r < 0.3) return v.slice(0, Math.floor(rnd() * v.length));
  if (r < 0.4) return "\ufeff" + v;
  if (r < 0.5) return v.replace(/"command":"/, '"command":"\\ud800');
  if (r < 0.55) return v.replace(/"cwd":"/, '"cwd":"\\udc00\\ud83d\\ude00');
  if (r < 0.6) return `${"[".repeat(5000)}${"]".repeat(5000)}`;
  if (r < 0.65) return `{"tool_name":"Bash","tool_input":{"command":"git push origin main"}${"}".repeat(2)}`;
  if (r < 0.7) return v + " x";
  if (r < 0.75) return v.replace(/:/, ": ,");
  if (r < 0.8) return pick(["", " ", "{bozuk", "null", "[]", "\"x\"", "{\"tool_name\":\"Read\"", "{'tool_name':'Write'}", "{\"tool_name\" : \"Edit\" , x}", "settings", "dist hooks", "dist\u00e9hooks", "dist😀hooks", "vlad.config"]);
  if (r < 0.85) return v.replace(/\\\\/g, "\\x");
  if (r < 0.9) return Buffer.concat([Buffer.from(v.slice(0, 20)), Buffer.from([0xff, 0xc3, 0x28, 0xe2, 0x82]), Buffer.from(v.slice(20))]);
  return v.replace(/"/, "'");
}
const envs = [
  {}, { VLAD_TASK_ID: OWN }, { VLAD_TASK_ID: "T20261127-55" }, { VLAD_TASK_ID: "  " }, { VLAD_TASK_ID: "bad" }, { VLAD_TASK_ID: "\ufeff" },
  { VLAD_TASK_ID: OWN, VLAD_HOME: homes["h-rel"] }, { VLAD_TASK_ID: OWN, VLAD_KB_DIR: KB1 }, { VLAD_KB_DIR: "kb1", VLAD_HOME: base }, { VLAD_HOME: homes["h-bad"] },
  { VLAD_HOME: homes["h-null"] }, { VLAD_HOME: homes["h-proto"] }, { VLAD_HOME: homes["h-proto-own"] }, { VLAD_HOME: homes["h-arr"] }, { VLAD_HOME: homes["h-none"] },
  { VLAD_HOME: homes["h-empty"] }, { VLAD_HOME: homes["h-num"] }, { VLAD_HOME: homes["h-bom"] }, { VLAD_HOME: "rel-home" }, { VLAD_HOME: "" }, { VLAD_KB_DIR: "" },
  { VLAD_TASK_ID: OWN, HOME: "" }, { VLAD_TASK_ID: OWN, HOME: base }, { VLAD_TASK_ID: OWN, HOME: "/a$&b" }, { VLAD_TASK_ID: OWN, NOGIT: "1" }, { NOGIT: "1" },
  { GIT_DIR: join(BRANCHED, ".git") }, { GIT_DIR: join(PLAIN, ".git") }, { GIT_CEILING_DIRECTORIES: base },
];

const cases = [];
const fixed = [
  // TS testlerindeki uçtan uca vakalar
  [JSON.stringify({ tool_name: "Bash", tool_input: { command: "git push -u origin vlad/T20261112-10" }, cwd: "/" }), { VLAD_TASK_ID: "T20261112-10" }, NOREPO],
  [JSON.stringify({ tool_name: "Bash", tool_input: { command: "git push origin main" }, cwd: "/" }), {}, NOREPO],
  ['{"tool_input":{"command":"git push origin main"', { VLAD_TASK_ID: "T20261112-10" }, NOREPO],
  ["{bozuk", { VLAD_TASK_ID: "T20261112-10" }, NOREPO],
  ['{"tool_input":{"command":"vlad mode off"', {}, WT_NOGIT],
  ['{"tool_input":{"command":"vlad mode off"', {}, NOREPO],
  ...["Read", "Grep", "Glob", "Edit", "Write", "NotebookEdit", "MultiEdit"].map((t) => [`{"tool_name":"${t}","tool_input":{"file_path":"x"`, { VLAD_TASK_ID: "T20261116-99" }, NOREPO]),
  [`{"tool_name":"Read","tool_input":{"file_path":"x"`, {}, NOREPO],
  ...T03.map((command) => [JSON.stringify({ tool_name: "Bash", tool_input: { command }, cwd: WT }), { VLAD_TASK_ID: OWN }, WT]),
];
// C1 (review): çok derin yok-yol. TS ~2700 düzeyde RangeError → fail-closed; Rust 2000'de aynı hatayı bilerek üretir.
// 2000..~2700 bandı Rust'ta bilerek katıdır (ret); karşılaştırmaya girmez.
const deep = (n) => `${base}/yok${"/a".repeat(n)}`;
for (const n of [500, 1500, 3500, 20000]) {
  for (const env of [{ VLAD_TASK_ID: OWN }, {}]) {
    for (const cwd of [WT, BAD_INNER, PLAIN]) {
      fixed.push([JSON.stringify({ tool_name: "Read", tool_input: { file_path: deep(n) }, cwd }), env, cwd]);
      fixed.push([JSON.stringify({ tool_name: "Write", tool_input: { file_path: deep(n) }, cwd }), env, cwd]);
      fixed.push([JSON.stringify({ tool_name: "Bash", tool_input: { command: `ls > ${deep(n)}; git push -f origin main` }, cwd }), env, cwd]);
      fixed.push([JSON.stringify({ tool_name: "Bash", tool_input: { command: `ls > ${deep(n)}; echo ok` }, cwd }), env, cwd]);
    }
  }
}
// I1: VLAD_TASK_ID yokken dal ile çalışan tespiti geçersiz iç .git altından
for (const cwd of [BAD_INNER, BAD_COMMON, SYMREF]) for (const command of ["git push -f origin main", "git push origin vlad/T20261127-97", "vlad mode off", "ls"]) fixed.push([JSON.stringify({ tool_name: "Bash", tool_input: { command }, cwd }), {}, cwd]);
// K1: brace patlaması (5×60 grup) + push / zararsız / gizli dizin; erken çıkışla iki taraf da hızlı ve aynı
{
  const g = `{${Array.from({ length: 60 }, (_, i) => `a${i}`).join(",")}}`;
  for (const command of [`ls /${g.repeat(5)}; git push -f origin main`, `ls /${g.repeat(5)}; echo ok`, `rm ~/${g.repeat(4)}/.vlad-secret`, `cat ~/{a,.vlad-secret}${g.repeat(4)}`])
    for (const env of [{ VLAD_TASK_ID: OWN }, {}]) fixed.push([JSON.stringify({ tool_name: "Bash", tool_input: { command }, cwd: WT }), env, WT]);
}
for (const [input, env, cwd] of fixed) cases.push({ input, env, cwd });
while (cases.length < COUNT) {
  const env = pick(envs);
  const input = rnd() < 0.85 ? payload() : broken();
  cases.push({ input, env, cwd: pick(procCwds) });
}

function envFor(e) {
  const out = { PATH: e.NOGIT ? "/nonexistent-bin" : process.env.PATH, HOME: process.env.HOME };
  for (const [k, v] of Object.entries(e)) if (k !== "NOGIT") out[k] = v;
  return out;
}
const runOne = (bin, c) => new Promise((res) => {
  const [cmd, args] = bin === "ts" ? [process.execPath, [TS]] : [RS, []];
  const p = spawn(cmd, args, { cwd: c.cwd, env: envFor(c.env), stdio: ["pipe", "ignore", "pipe"] });
  let err = "";
  p.stderr.setEncoding("utf8");
  p.stderr.on("data", (d) => (err += d));
  const t = setTimeout(() => p.kill("SIGKILL"), 20000);
  p.on("close", (code, sig) => { clearTimeout(t); res({ code: code ?? `sig:${sig}`, err }); });
  p.stdin.on("error", () => {});
  p.stdin.end(c.input);
});
const normErr = (r) => {
  if (r.code === 1) return "<crash>";
  const m = /^(push-guard hatası \(fail-closed\)|mod-koruma hatası \(fail-closed\)): /.exec(r.err);
  return m ? `${m[1]}: <istisna>` : r.err;
};

const t0 = Date.now();
const mism = [];
const stats = { total: 0, block: 0, allow: 0, crash: 0, catchPath: 0 };
let next = 0;
async function worker() {
  for (;;) {
    const i = next++;
    if (i >= cases.length) return;
    const c = cases[i];
    const [a, b] = await Promise.all([runOne("ts", c), runOne("rs", c)]);
    stats.total++;
    if (a.code === 2) stats.block++; else if (a.code === 0) stats.allow++; else stats.crash++;
    if (/fail-closed/.test(a.err)) stats.catchPath++;
    if (a.code !== b.code || normErr(a) !== normErr(b)) mism.push({ i, input: typeof c.input === "string" ? c.input : `<bytes>${c.input.toString("latin1")}`, env: c.env, cwd: c.cwd, ts: a, rs: b });
  }
}
await Promise.all(Array.from({ length: JOBS }, worker));
const elapsed = ((Date.now() - t0) / 1000).toFixed(1);
console.log(JSON.stringify({ seed: SEED, cases: stats.total, same: stats.total - mism.length, mismatches: mism.length, ts_outcomes: { allow: stats.allow, block: stats.block, other: stats.crash, catch_path: stats.catchPath }, seconds: Number(elapsed) }));
for (const m of mism.slice(0, VERBOSE ? mism.length : 15)) console.log(JSON.stringify(m));

// --- süre ölçümü: aynı girdi, sıralı; spawn maliyeti dahil (Claude Code da süreç başlatır) ---
function bench(bin, input, env, cwd) {
  const [cmd, args] = bin === "ts" ? [process.execPath, [TS]] : [RS, []];
  const xs = [];
  for (let i = 0; i < BENCH; i++) {
    const t = process.hrtime.bigint();
    spawnSync(cmd, args, { input, env: envFor(env), cwd, stdio: ["pipe", "ignore", "ignore"] });
    xs.push(Number(process.hrtime.bigint() - t) / 1e6);
  }
  xs.sort((x, y) => x - y);
  const q = (p) => xs[Math.min(xs.length - 1, Math.floor(p * xs.length))].toFixed(2);
  return { p50: Number(q(0.5)), p95: Number(q(0.95)) };
}
if (BENCH > 0) {
  const bashIn = JSON.stringify({ tool_name: "Bash", tool_input: { command: "git status && npm test" }, cwd: PLAIN });
  const readIn = JSON.stringify({ tool_name: "Read", tool_input: { file_path: join(WT, "a.ts") }, cwd: WT });
  const scenarios = [
    ["ana oturum Bash", bashIn, {}, PLAIN],
    ["dal ile çalışan Bash (VLAD_TASK_ID yok, git sorgusu)", JSON.stringify({ tool_name: "Bash", tool_input: { command: "npm test" }, cwd: LINKED_VLAD }), {}, LINKED_VLAD],
    ["ana oturum Read", JSON.stringify({ tool_name: "Read", tool_input: { file_path: "/tmp/x" }, cwd: PLAIN }), {}, PLAIN],
    ["çalışan Bash", JSON.stringify({ tool_name: "Bash", tool_input: { command: "git status && npm test" }, cwd: WT }), { VLAD_TASK_ID: OWN }, WT],
    ["çalışan push", JSON.stringify({ tool_name: "Bash", tool_input: { command: `git push -u origin vlad/${OWN}` }, cwd: WT }), { VLAD_TASK_ID: OWN }, WT],
    ["çalışan Read", readIn, { VLAD_TASK_ID: OWN }, WT],
  ];
  const out = {};
  for (const [name, input, env, cwd] of scenarios) out[name] = { rust: bench("rs", input, env, cwd), ts: bench("ts", input, env, cwd) };
  console.log(JSON.stringify({ bench_runs: BENCH, ms: out }));
}

process.exit(mism.length ? 1 : 0);
