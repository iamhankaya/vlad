import { describe, expect, it } from "vitest";
import { checkWorkerMode } from "../../src/hooks/mode-guard.js";
import { checkWorkerPush, MAX_WORKER_CMD } from "../../src/hooks/push-guard.js";

const ID = "T20261112-10";

describe("F-vlad-324: çalışan git push — katı tam-komut kalıbı", () => {
  it("geçer: yalnız kalıp (isteğe bağlı cd öneki, -u, 2>&1)", () => {
    for (const cmd of [`git push origin vlad/${ID}`, `git push -u origin vlad/${ID}`, `git push --set-upstream origin vlad/${ID}`, `git push origin vlad/${ID} 2>&1`,
      `cd /Users/x/dev/vlad-wt/${ID} && git push origin vlad/${ID}`, `  git push -u origin vlad/${ID}  `, `git push origin \\\nvlad/${ID}`])
      expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
  });
  it("reddedilir: bypass örnekleri (+, ref, refspec, bayrak, global seçenek, sarmalayıcı, zincir, alt kabuk, tırnak, satır devamı, alias)", () => {
    for (const cmd of [
      `git push origin vlad/${ID} +main`, `git push origin +vlad/${ID}`, `git push origin vlad/${ID} main`, `git push -u origin vlad/${ID} main`, `git push origin vlad/${ID}:main`, `git push origin HEAD:vlad/${ID}`,
      `git push origin :vlad/${ID}`, `git push -uvf origin vlad/${ID}`, `git push -fu origin vlad/${ID}`, `git push --no-verify origin vlad/${ID}`, `git push origin vlad/${ID} --no-verify`,
      `git push --mirror origin`, `git push --prune origin vlad/${ID}`, `git push -o x=y origin vlad/${ID}`, `git push --force-with-lease origin vlad/${ID}`, `git push --delete origin vlad/${ID}`,
      `git push origin vlad/T20261112-99`, `git push origin main`, `git push`, `git push upstream vlad/${ID}`, `git push --all origin`, `git push --tags origin`,
      `git push origin vlad/${ID} && git push origin main`, `git push origin vlad/${ID}; git push -f origin main`, `git push origin vlad/${ID} | tail -3`, `git push origin vlad/${ID} > /tmp/x`,
      "git push origin $(echo main)", `git push origin 'vlad/${ID}'`, `git push origin vlad/${ID}$X`,
      `git -c remote.origin.pushurl=/x push origin vlad/${ID}`, `git -c core.hooksPath=/x push origin vlad/${ID}`, `git -C /w push origin vlad/${ID}`, `git --git-dir=/g push origin vlad/${ID}`,
      `git >/dev/null push origin main`, `timeout 30 git push origin vlad/${ID}:main`, `timeout 30 git push origin vlad/${ID}`, `nohup git push origin vlad/${ID}`, `env -i git push origin main`, `time git push origin main`,
      `true & git push origin main`, `(git push origin main)`, `if true; then git push origin main; fi`, `{ git push origin main; }`, `FOO=1 git push origin main`, `command git push origin main`, `/usr/bin/git push origin main`,
      `bash -lc 'git push origin main'`, `sh -ec 'git push -f origin main'`, `echo $(git push -f origin main)`, `git -c alias.p=push p origin +main`, "git config alias.p push",
      `git 'push' origin main`, `git "push" origin vlad/${ID}:main`, `"git" push origin +main`, `git p\\ush origin main`,
      "git \\\npush --force origin main", "git \\\r\npush origin main", "git push \\\n--force origin vlad/T20261112-10", `cd x && git push origin vlad/${ID}:main`, `cd x; git push origin vlad/${ID}`,
      `git push origin vlad/${ID}\ngit push -f origin main`,
    ]) expect(checkWorkerPush(cmd, ID), JSON.stringify(cmd)).not.toBeNull();
  });
  it("push anmayan komutlara dokunmaz; git+push birlikte geçen commit mesajı bilinen yanlış pozitif", () => {
    for (const cmd of ["git status", "git pull origin main", "npm test", "git log --oneline", `git commit -m "fix alias.foo"`, "git config --get alias.p", `git commit -F /tmp/msg`, `echo push`])
      expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
    for (const cmd of [`git commit -m "fix; git push guard"`, `git log --grep='git push'`]) expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
  });
  it("T20261130-01: `push-guard` yol/dosya/ileti adı push sözcüğü değildir; gerçek push biçimleri kalıp dışı kalır", () => {
    for (const cmd of ["git add native/push-guard/src/mode_guard.rs", "git log --oneline -- src/hooks/push-guard.ts", "git status --short src/hooks/push-guard-hook.ts", `git commit -m "fix: push-guard"`,
      "git diff --stat && node scripts/push-guard-diff.mjs --count 10", "git --version; node scripts/push-guard-diff.mjs", "git add Push-Guard/x"])
      expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
    for (const cmd of ["git push origin main", "git add native/push-guard/x && git push -f origin main", `git commit -m "push-guard"; git push origin main`, "git -c alias.push-guard=push push-guard origin main",
      "git config alias.pg push", "git push-guard; git push origin +main", "git push -guard origin main"])
      expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
  });
  it("F-vlad-405: büyük/küçük harf duyarsız tetik — GIT/Git/PUSH biçimleri (macOS/Windows'ta git'i çalıştırır) kalıp dışı kalır ve reddedilir", () => {
    for (const cmd of ["GIT push --force origin main", `Git push origin vlad/${ID}`, "git PUSH origin main", "gIt Push -f origin main", `GIT -C /w PUSH origin vlad/${ID}`, `G"I"T push origin main`])
      expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
    expect(checkWorkerPush("GIT status", ID)).toBeNull();
    for (const cmd of ["gıt push", "git puſh"]) expect(checkWorkerPush(cmd, ID), cmd).toBeNull(); // non-unicode /i ASCII dışını katlamaz (Rust (?i-u) ile aynı)
  });
  it("F-vlad-425 K1: üstel geri izleme yok (sözcük döngüsü); büyük girdi < 100 ms ve karar doğru", () => {
    for (const cmd of [`git ${"-c ".repeat(42)}x; git push --force origin main`, `git ${"--git-dir ".repeat(20000)}send-pack o m`, `${"git -c x ".repeat(5000)}send-pack`, `git ${"-c ".repeat(60)}send-pack origin main`]) {
      const t = performance.now();
      const r = checkWorkerPush(cmd, ID);
      expect(performance.now() - t, cmd.slice(0, 30)).toBeLessThan(100);
      if (!cmd.endsWith("send-pack")) expect(r, cmd.slice(0, 30)).not.toBeNull();
    }
  });
  it("F-vlad-425 K1: kabuk sarmalayıcı, .exe, kaçışlı boşluk, ikame değer, takma ad, ${IFS}, yönlendirme", () => {
    for (const cmd of [
      "bash -c 'git send-pack origin main'", `sh -c "git send-pack origin main"`, `eval "git send-pack origin main"`, "git.exe send-pack origin main", "/mingw64/bin/git.exe send-pack origin main",
      "git -C /my\\ dir send-pack origin main", "git -c remote.a\\ b.url=x send-pack origin main", "git -C $(git rev-parse --show-toplevel) send-pack origin main", "git -C `pwd` send-pack origin main",
      "git -c alias.x=send-pack x origin main", `git -c "alias.x=!git send-pack origin main" x`, "git${IFS}send-pack origin main", "git $IFS send-pack origin main", "echo $(git send-pack origin main)", "echo `git send-pack origin main`",
      "git >/dev/null send-pack origin main", "git > /dev/null send-pack origin main", "git 2>&1 send-pack origin main", "git -c a=b -C /w --git-dir /g --no-pager http-push x",
      "git Send-Pack origin main", "git config alias.sp send-pack", "git config alias.sp '!git send-pack origin main'", "git -C $'/my dir' send-pack origin main", "$(git --exec-path)/git-send-pack origin main", `"$(git --exec-path)/git-send-pack" origin main`,
    ]) expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
    for (const cmd of ["git config user.name x", "git config --get alias.p","git -c alias.x=status x", "git -C /my\\ dir log -- send-pack.c", `bash -c 'git log -- http-push.c'`, "git.exe status", "echo $(git rev-parse HEAD)"]) expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
  });
  it("F-vlad-425 tur 2: K1 config karesel değil; K2 http-push yalnız dosya adı; K3 ters eğik çizgili ikili, ALIAS., send-pack>o; ANSI-C, süslü genişleme, xargs, dinamik alt komut, NAME=aile", () => {
    for (const cmd of [
      `${"git config ".repeat(3600)}; git push --force origin main`, `git -c Alias.x=http-push x`, `git -c ALIAS.X=send-pack x origin main`, "git {http-push,} https://h/r.git main", "git {send-pack,} origin main", "git $(echo http-push) https://h/r.git main", "git $c origin main",
      String.raw`"C:\Program Files\Git\cmd\git.exe" send-pack origin main`, "git send-pack>o origin main", "git send-pack.exe origin main", "git --exec-path send-pack origin main",
      "git -c a.b=$(echo ')') send-pack origin main", `git -C $(echo ")") send-pack origin main`, String.raw`bash -c $'git\tsend-pack origin main'`, String.raw`bash -c $'git\x20http-push https://h/r.git main'`,
      "echo send-pack origin main | xargs git", "X=send-pack git --config-env=alias.x=X x origin main", "GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=alias.x GIT_CONFIG_VALUE_0=send-pack git x origin main", "x=http-push; git ${x#http-} origin main",
    ]) expect(checkWorkerPush(cmd, ID), cmd.slice(0, 60)).not.toBeNull();
    for (const cmd of ["git add http-push.c", "git log --oneline -- http-push.c", "git config alias.st status", "git -c alias.l='log --oneline' l", "git config --get remote.origin.url", "cat docs/git-send-pack.md", "git -C $(echo ')') status"])
      expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
  });
  it("T20261130-03 R2: config değeri yalnız gönderimi etkileyen anahtarlarda (alias./url./remote./include) taranır; dinamik anahtar fail-closed", () => {
    for (const cmd of [`git config x "$(git config y)"`, `git config user.name "$(git config user.email)"`, "git config --global user.name `whoami`", `git config --get user.name "$(echo x)"`, `git config x "$(git config y)" 2>&1`, `git config -f x core.y "$(git config z)"`, `git config set user.name "$(id -un)"`,
      "git config --rename-section old new", "git config --remove-section alias", "git config x.y $KV", "git config --global user.name $N", "git config -- x $KV", "git config branch.x.merge \"$u\"", "git config x 2> $f"])
      expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
    for (const cmd of [
      "git config alias.p '!git push'", "git config --global alias.p '!git push origin main'", "git config alias.sp send-pack", "git config alias.sp '!git send-pack origin main'", `git config alias.sp "$(echo send-pack)"`,
      "git config --global Alias.sp send-pack", "git config -f x alias.sp send-pack", "git config set alias.sp send-pack", `git config "$(echo alias.sp)" send-pack`, "git config $k send-pack", "git config $k $v",
      `git config url.x.insteadOf "$(echo send-pack)"`, `git config remote.o.pushurl "$(x)"`, "git config include.path send-pack", `git config x "$(git send-pack origin main)"`,
      // review: değer alan seçenek (kısa/önek) anahtar konumunu kaydırır; rename-section; çalıştırılabilir anahtarlar; değer aile adı
      `git config -t path "$(echo alias.sp)" send-pack`, `git config set -t path "$(echo alias.sp)" send-pack`, `git config --typ path "$(echo alias.sp)" send-pack`, `git config --fil .git/config "$(echo alias.sp)" send-pack`,
      `git config --comm c "$(echo alias.sp)" send-pack`, "git config -t path $k send-pack", "git config $(echo alias.sp send-pack)",
      "git config --rename-section x alias", "git config rename-section x Alias", "git config --rename-section x $s", "git config rename-section x url.y",
      "git config credential.helper '!git send-pack origin main'", "git config core.pager '$(echo git) send-pack origin main'", "git config core.sshCommand '`echo git` send-pack origin main'",
      // tur 2 (kör inceleme): son konumsal dinamik, öncesinde gerçek statik anahtar yok → sözcük bölünmesi anahtar+değer üretir
      "git config set $(printf 'alias.%s %s-pack' sp send)", "git config -f .git/config $(printf 'alias.%s %s-pack' sp send)", "git config --type path $(printf 'alias.%s %s-pack' sp send)",
      "git config --comment c $(printf 'alias.%s %s-pack' sp send)", "git config --default d $(printf 'alias.%s %s-pack' sp send)", "git config set --local $(printf 'alias.%s %s-pack' sp send)",
      "git config set $(cat k.txt)", "git config set `cat k.txt`", "K='alias.sp send-pack'; git config set $K", "git config --fi .git/config $(cat k.txt)", "git config --val v $(cat k.txt)", "git config --blob b $(cat k.txt)",
      // dinamik seçenek argümanı sözcük bölünmesiyle konumu kaydırır (`--type $v alias` → `--type path alias.sp send-pack alias`)
      "git config --type $v alias", "git config -f $(printf '.git/config alias.sp send-pack') x", "git config -- x.y $(cat k) z",
      // tur 3 (kör inceleme): tek harfli uzun önek ve kısa seçenek demeti değer alır
      "git config --t path $(printf 'alias.%s %s-pack' sp send)", "git config set --t path $(cat k.txt)", "git config --c x $(cat k.txt)", "git config --d x $(cat k.txt)", "git config --v x $(cat k.txt)",
      "git config -zt path $(cat k.txt)", "git config -zf .git/config $(cat k.txt)", "git config set -zt path $(cat k.txt)", "git config -lf .git/config $(cat k.txt)", "git config --c '>' $(cat k.txt)",
      "git config x.sp send-pack", `git config x.sp '!git send-pack origin main'`, // `git config x.sp "$(echo …)"` serbest: tehlikeli adım rename-section (ret)
    ]) expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
  });
  it("tur 2: sınırın (16 KB) hemen altındaki en kötü girdiler push-guard ve mode-guard'da 1 sn altında", () => {
    const fit = (s: string) => s.slice(0, MAX_WORKER_CMD - 40) + "; echo done";
    const worst = [
      fit("echo " + "$(a) ".repeat(4000)), fit("git config ".repeat(2000)), fit("git config " + "$(git config ".repeat(900)), fit("git " + "$(".repeat(8000)), fit("git -c alias.a=" + "$(git -c alias.b=".repeat(400)),
      fit("git " + "-c ".repeat(5000)), fit("git " + "--git-dir ".repeat(1600)), fit("git ".repeat(4000)), fit("echo " + "`a` ".repeat(4000)), fit("bash -c '" + "git config ".repeat(1400) + "'"), fit("echo " + "$'a\\x20b' ".repeat(2000)),
    ];
    for (const cmd of worst) {
      let t = performance.now();
      checkWorkerPush(cmd, ID);
      expect(performance.now() - t, "push " + cmd.slice(0, 30)).toBeLessThan(1000);
      t = performance.now();
      checkWorkerMode("Bash", { command: cmd }, "/nonexistent-kb", { vladHome: "/nonexistent-home", cwd: "/tmp" });
      expect(performance.now() - t, "mode " + cmd.slice(0, 30)).toBeLessThan(1000);
    }
  });
  it("F-vlad-425: send-pack/http-push/remote-<yardımcı> push sınıfındadır (kalıp dışı ret; P5: send-pack için izinli dal yok)", () => {
    for (const cmd of [`git send-pack origin vlad/${ID}`]) expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
    for (const cmd of [
      "git send-pack origin main", "git send-pack /srv/repo.git main", "git send-pack --force origin main", `git send-pack origin vlad/${ID}:main`, "git send-pack --all origin",
      "git http-push https://h/r.git main", "git remote-https origin https://h/r.git", "git remote-http origin http://h/r.git", "git remote-ext origin x", "git remote-curl origin https://h/r.git",
      "git -c core.sshCommand=x send-pack origin main", "git -C /w send-pack origin main", "git --git-dir=/g send-pack origin main", "git --git-dir /g send-pack origin main", `git -c "a b" -C /w send-pack origin main`,
      "git --no-pager send-pack origin main", "/usr/bin/git send-pack origin main", "GIT send-pack origin main", "FOO=1 git send-pack origin main", "(git send-pack origin main)", "true && git send-pack origin main",
      "git-send-pack origin main", "/usr/lib/git-core/git-send-pack origin main", "/usr/lib/git-core/git-http-push https://h/r.git main", "git-remote-https origin https://h/r.git",
      `git send-pack origin vlad/${ID} main`, `cd /x && git send-pack origin vlad/T20261112-99`,
    ]) expect(checkWorkerPush(cmd, ID), cmd).not.toBeNull();
    for (const cmd of ["git log -- send-pack.c", `git commit -m "send-pack notu"`, "git add builtin/send-pack.c http-push.c", "git diff -- remote-curl.c", "git log --oneline -- http-push.c", "git remote -v", "git remote add send-pack x",
      "git status", "git commit -m 'remote-https notu'"])
      expect(checkWorkerPush(cmd, ID), cmd).toBeNull();
  });
  it("kimlik bilinmiyorsa yalnız vlad/T… biçimi aranır", () => {
    expect(checkWorkerPush("git push origin vlad/T20261112-10", null)).toBeNull();
    expect(checkWorkerPush("git push origin vlad/main", null)).not.toBeNull();
  });
});
