# Uzaktan onay (`vlad approver`): korunan işlemler için telefondan onay

> **Önce okuyun: güvenlik sınırı.** Telefon onayı kimlik doğrulaması değildir. Aynı OS kullanıcısı (UID) altında çalışan kötü niyetli bir süreç mod anahtarını okuyup kendi token'ını üretebilir; bu tasarım buna karşı koruma sağlamaz (kapsam dışı; gerçek sınır ayrı OS kullanıcısı gerektirir). Sağladığı şey: VLAD oturumu `VLAD_MODE_TOKEN`'sız çalışırken korunan işlemi (`mode night|watch|off`, `install`, `setup`) yalnız kullanıcı telefondan tam komutu görüp onaylarsa yapabilir. ntfy.sh'ta kimlik doğrulama yoktur: onay yetkisi, gizli istek konusunu görebilmeye eşdeğerdir; konu sızarsa gözlemci sahte bildirim yayınlayabilir ya da onay verebilir. Konu adını paylaşmayın; şüphede `vlad approver rotate`.

Tasarım: `docs/superpowers/specs/2026-11-13-vlad-mode-token-design.md` (VMT2 notu). Yalnız macOS (launchd); Windows kapsam dışı.

## Nasıl çalışır

`vlad mode request <komut> [argümanlar]` isteği `approver/inbox/` altına yazar; launchd'deki `vlad approver run` servisi isteği doğrular (komut yolu manifestte olmalı; eski beş işlem ayrıca sıkı şemayla), telefona ntfy bildirimi gönderir (Reddet / Onayla düğmeleri). Onay gelince servis o tam komutu tek kullanımlık, işleme bağlı bir token (VMT2) ile çalıştırır. Gelen port yoktur (yalnız giden `https`). Süre: istek 5 dk, token 60 sn. Tek bekleyen istek, 30 sn soğuma, saatte 6, günde 20; 3 art arda ret/süre dolumu 1 saat kilitler; kilit 1 saat sonunda kendiliğinden açılır, istersen `vlad approver unlock` ile erken açarsın.

## Kurulum (terminalde, VLAD oturumunun dışında)

```bash
vlad mode token                 # mod anahtarı yoksa üretir (bkz. mod-belirteci-etkinlestirme.md)
export VLAD_MODE_TOKEN=$(vlad mode token)
vlad approver install           # TTY'ye gizli abonelik URL'sini basar
```

URL'yi ntfy uygulamasında abone olun (iOS/Android ayrı). `--server <url>` yalnız `https`. Çalışan oturumları kurulum yapamaz ve istek yazamaz.

## Deneme

```bash
vlad mode request night --until 23:00 --note "deneme"   # bildirim telefona gelir
vlad mode request --wait night --until 23:00             # sonuç gelene kadar bekler (varsayılan 310 sn)
vlad approver status
vlad approver requests --json --limit 5
```

`--wait` değersizdir; süre için `--wait-seconds <n>`. **Kapsam (karar 2026-11-20, seçenek A):** manifestteki (`src/commands/manifest.ts`) her vlad komut yolu istenebilir (ör. `monitor install`, `approver install`, `task set <id> cancelled --reason …`); yürütülen hâlâ yalnız `node <cli> <argv>` (kabuk/başka program yok). Reddedilenler (manifest türevi, yeni `console: none` komut otomatik engellenir): `console: none` olan her komut yolu (`mode request`, `mode token`, `approver run|install|uninstall|rotate|unlock`, `task close|release|repin`, `audit setup` …), `remote` ve `agent *` ve manifestte olmayan her yol; bilinçli izin kümesi yalnız `mode night|watch|off`, `install`, `setup`, `monitor install|uninstall`, `memwatch install|uninstall`, `hunter install|uninstall` (son ikisi argüman almaz: ek bayrak/pozisyonel `bad_flag`). **Daemon kurulumları:** kullanıcı her zaman bilgisayar başında değildir; bundan sonra eklenen her launchd/daemon kurulum komutu (`<x> install|uninstall`) de bu kümeye girmeli (`src/approver/request.ts` `PROTECTED_OPS`, argümansızsa `NO_ARG_OPS`; uzun sürüyorsa `src/approver/exec.ts` `PROTECTED_EXEC_TIMEOUT_MS`), aksi hâlde manifestteki `console: none` yüzünden telefondan istenemez. VMT2 belirteci yalnız bu korunan kümeye verilir (diğer komutlar `VLAD_MODE_TOKEN` görmez). `approver install` terminalde kalır (kendini yeniden kurarken servisi öldürürdü). TTY isteyen `monitor|memwatch|hunter install|uninstall` telefondan çalışır: serviste TTY olmasa da geçerli, bu argv'ye bağlı, tek kullanımlık onay belirteci (VMT2) yeterlidir (çalışan reddi ve mod yetkisi aynen). Sonuç bildirimi ntfy'ye yalnız durum + çıkış kodu + kısa kimlik gönderir; stdout/stderr yalnız yerel sonuç dosyasındadır. Bildirimde çalışacak argv birebir görünür (boşluklu/boş değer JSON tırnaklı; genel komutlarda ASCII dışı her karakter `\uXXXX` gösterilir, benzer harf/birleştirici işaret aldatmacası görünür olsun diye; yürütülen argv değişmez); uzun istek kırpılmaz, `too_large` ile reddedilir. Her çalıştırma `approver.log`'a ve `results/<id>.json`'a (isteyen, argv, onay zamanı `approvedAt`, çıkış kodu) yazılır; `VLAD_TASK_ID` olan çalışan istek açamaz. Eski beş işlemin şemaları: `night` (`--until`, `--until-task`, `--push`, `--except`, `--projects`, `--note`), `watch on|off`, `off`, `install` (`--remove-menu`), `setup --upgrade [--yes] [--confirm]` (cli + global skill'ler + hooks uygulanır; `--upgrade --only` reddedilir), `setup --uninstall <hooks|global-skills|config>` ve `setup --only permissions`. Uzaktan `setup --answers`/düz `setup` yoktur. **`setup --only permissions`** (T20261129-10): VLAD oturumu mod belirteci alamadığından settings.json'daki PreToolUse push-guard/mode-guard kancasını telefon onayıyla yazmanın yolu budur; şema dardır: `--only` + tek izinli parça (`ONLY_PARTS` açık listesi, şimdilik yalnız `permissions`), ek bayrak/ikinci parça/virgüllü liste (`--yes`, `--confirm`, `--answers`, `--dry-run`, `permissions,hooks`) reddedilir. Bildirim `Parça: permissions` + etkiyi (`~/.claude/settings.json` PreToolUse kancası + çalışan push/CI izin kalıpları) gösterir. Approver yürütmede (`execArgvFor`, `service.ts`) sabit `--answers {"perms":true} --confirm permissions-write` ekler (istemci bunları yazamaz; `claudedirs` yazılmaz); VMT2 belirteci ve executor AYNI genişletilmiş argv'ye bağlanır (çocuğun `requireModeAuthority`'si `process.argv`'yi karşılaştırır; uçtan uca test `test/approver/setup-permissions-e2e.test.ts`), `results/<id>.json` ve `approver.log` hem onaylanan `argv`'yi hem yürütülen `execArgv`'yi kaydeder. Bildirim `Dış etki: permissions-write` ve yazılacak allow kalıplarını (`git push origin vlad/*`, `gh run …`, `gh workflow run * --ref vlad/*`; tüm Claude oturumları) açıkça sayar. `dist/hooks/push-guard-hook.js` yokken kayıtlı çalışan başka bir VLAD kancası varsa kurulum onu değiştirmez, hata verir (fail-open olmasın). Yazılan kanca `vlad setup`'ın ürettiği tek kanonik komuttur (`mergePushGuard`: yalnız ekler/yeniler, eski VLAD varyantını yenisiyle değiştirir, kullanıcının başka kancasına dokunmaz); uzaktan istek kancayı kaldıramaz ya da zayıflatamaz. Yeni parça eklemek `ONLY_PARTS` + aynı güvenlik değerlendirmesi + gerekçe ister. `--upgrade`'e permissions eklenmedi: o yol her yükseltmede settings.json izinlerini de değiştirirdi (geniş, onay metni yanıltıcı olurdu). `--note` üçüncü tarafa görünür; en çok 60 bayt, aşan istek `too_large` ile reddedilir (kesilmez; bildirimdeki metin yürütülen/kaydedilen metindir); nota sır yazmayın.

**Gizlilik ve dolaylı etki (okuyun):** istek argv'si ntfy bildirimine düz metin gider; argümana sır (parola, token, anahtar) yazmayın. İzinli komutlardan bazıları kendi başlarına başka süreç çalıştırır: `task gate` (projenin gate komutu), `task launch`/`resume` (çalışan oturumu açar), `kb commit --push` (kb deposunu uzağa gönderir), `monitor install`/`memwatch install` (launchd servisi), `hunter install` (`cargo install --path <hunterRepo>`: reponun derleme betikleri çalışır, ilk `hunter index`, launchd `dev.hunter.watch`; yürütme bütçesi 60 dk, bu sürede servis yeni isteğe `busy` döner; `--wait` varsayılanı 310 sn'den önce bitmeyebilir, sonuç yine ntfy'ye ve `results/<id>.json`'a düşer). Onayladığınız şey yalnız görünen argv değil, o komutun dolaylı çalıştıracağı süreçlerdir; telefondaki onay bunların hepsini kapsar.

## Konu döndürme ve kaldırma

- `vlad approver rotate`: yeni gizli konu, bekleyen istek reddedilir, yeni URL TTY'ye basılır; telefonda yeniden abone olun.
- `vlad approver uninstall`: servisi durdurur, plist ve `approver/` altını siler; `used/` (tek kullanımlık token kayıtları) ve mod anahtarına dokunmaz.
- `vlad mode token --reset|--disable`: anahtar değişir; bekleyen onay `key_changed`/`key_disabled` ile reddedilir.

## Sorun giderme

| Belirti | Bak |
|---|---|
| `approver yanıt vermiyor` | `vlad approver status`; servis kurulu/çalışıyor mu (`launchctl print gui/$UID/com.vlad.approver`) |
| `kilitli` | 3 ret/süre dolumu: 1 saat sonra kendiliğinden açılır; erken açmak için `vlad approver unlock` (terminalde, mod yetkisiyle) |
| `meşgul` / `hız sınırı` | bekleyeni onaylayın/reddedin ya da süresini bekleyin |
| `mod belirteci etkin değil` | önce `vlad mode token` |
| Sonuç `interrupted` | servis çöktü; işlem çalışmış olabilir, terminalde `vlad mode status` ile doğrulayın (otomatik yeniden çalıştırma yoktur) |
| Günlük | gizli dizin altında `approver/approver.log` (gövde/sır içermez) |

Gizli dizinin üst dizini grup/dünya yazılabilirse (`$HOME` 0775; sticky hariç) `approver install` ve servis başlangıcı reddedilir (kasıtlı; macOS varsayılanı 0750/0755 geçer). İstek metinlerinde (`--note` dahil) kontrol/biçim/boşluk karakterleri (Unicode Cc, Cf, Zs, Zl, Zp; ASCII boşluk hariç) ve görünmez dolgu/varyasyon karakterleri reddedilir; bu yüzden emoji varyasyon seçicisi U+FE0F içeren emoji (ör. ❤️) `control_char` ile reddedilir (bilinçli). Çalışan oturumlarında hook, Read/Grep/Glob araçlarının gizli dizine (anahtar, approver spool) erişimini de reddeder (`vlad setup --upgrade` yeni matcher'ı yazar). Sonuç bildirimi güvenlik kanıtı değildir; kesin durum için `approver requests`/`mode status`.

## Bilinen sınırlar

Gerçek ntfy.sh yanıt örneği doğrulama fazında telefonla alınır; bildirim akışı belge türevli varsayımdır (düğme POST gövdesi akışta `message` olarak görünür varsayımı). Windows servisi, Telegram, self-host ntfy, ayrı OS kullanıcısı ve QR çıktısı kapsam dışıdır.
