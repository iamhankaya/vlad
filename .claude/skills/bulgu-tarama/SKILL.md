---
name: bulgu-tarama
description: Bir ya da birkaç projenin açık düşük/bilgi (isteğe bağlı orta) bulgularını kodla karşılaştırıp gruplar, kör ikinci gözle doğrular ve güvenli olanları toplu kapatır; gri olanları kullanıcıya sorar. Kullan - kullanıcı "/bulgu-tarama", "eski bulguları tara/temizle", "düşük bulguları kapat" dediğinde ya da bir projede bulgu yığını biriktiğinde.
---

# /bulgu-tarama — bulgu hijyeni taraması

VLAD ana oturumu yürütür. Kb'ye **yalnız `vlad` CLI** ile yazılır (elle düzenleme yok). Karar kuralları D-genel-008 (bulgu döngüsü) ve D-genel-033 (yalnız orta ve üstü bulgu kaydı) ile uyumludur; merge/push CLAUDE.md "Yetki sınırları"na göre açık onay ister (süreli kapı yetkisi D-genel-015/017 bitti); kod değiştirmez.

## Girdi

- **Proje(ler):** bir ya da birden çok slug (belirtilmezse sor).
- **Önem:** varsayılan `düşük,bilgi`; kullanıcı isterse `orta` eklenir. `kritik`/`yüksek` hiç taranmaz. Bu tarama yalnız **eski** düşük/bilgi yığınını eritir: D-genel-033'ten beri `/digest` yeni düşük/bilgi bulgu açmaz, bu yüzden tarama yeni birikim üretmez.
- **Dondurulmuş proje:** kartı `paused`/`archived` olan proje taranmaz (D-genel-033); kullanıcı açıkça o projeyi adlandırırsa önce uyar ve onay iste. Durum: `vlad project list --json` → `status`.
- **Yaş süzgeci (isteğe bağlı):** `--older-than <gün>`.

Aday listesi: `vlad finding list --project <slug> --state open,deferred --severity <önemler> [--older-than <gün>] [--source <görev>] --json` (ayrıntı gövdede `detail`).

## Adım 1 — Öneri

1. Bulguları dosya/alan/konu ile grupla (başlık ve ayrıntıdaki yol/modül adlarından).
2. Grup başına bir **arka plan agent'ı** (`sonnet`) başlat; agent her bulguyu projenin güncel koduyla (`git log`, `grep`, dosya okuma) karşılaştırır ve bulgu başına tek öneri döndürür:
   - `kapat-fixed` — kodda karşılığı yok ya da sonradan düzeltilmiş. **Kanıt zorunlu:** commit hash'i veya `dosya:satır`.
   - `kapat-wontfix` — etkisiz/kabul edilebilir. **Gerekçe zorunlu.**
   - `birleştir` — başka bir bulguyla yinelenen; hedef `F-…` ID'si.
   - `kalsın` — hâlâ geçerli ya da emin değil.
3. Agent'lar kb'ye yazmaz; çıktıları **taslaktır**.

## Adım 2 — İkinci göz (kör)

`kapat-fixed`, `kapat-wontfix` ve `birleştir` önerilen **her** bulgu için ayrı bir bağımsız subagent (`sonnet`) başlat. Ona yalnız bulgu kaydı (başlık, ayrıntı, önem) ve kod verilir; **ilk agent'ın kararı, gerekçesi ve kanıtı verilmez**. Kendi kararını (`fixed`/`wontfix`/`yinelenen`/`kalsın` + kanıt/gerekçe) döndürür.

## Adım 3 — Karar

VLAD iki gözü karşılaştırır. **Otomatik kapatır yalnız şu durumda:** iki göz aynı sonuçta **ve**
- `fixed` için somut kod/commit kanıtı var (VLAD kanıtı kendisi doğrular: `git show`/dosya oku), ya da
- `wontfix` için bulgunun önemi `düşük` veya `bilgi`.

**Gri** (kullanıcıya grup tablosuyla sorulur: ID, başlık, iki gözün kararı, kanıt): iki göz ayrıştı; `orta` önemde `wontfix`; kanıt zayıf/dolaylı. Tablo grup başına verilir, kullanıcı grup ya da madde bazında karar verir.

**Asla otomatik kapatılmaz** (taramaya girse bile kullanıcıya sorulur ya da `kalsın`):
- `kritik` ve `yüksek` önemli bulgular;
- güvenlik etkili (auth, yetki, sır, imza, oturum, veri silme) bulgunun **`wontfix`** önerisi (D-genel-027: güvenlik bayrağı `fixed` kapatmayı artık engellemez; iki göz `fixed` dedi **ve** VLAD kanıtı kendisi doğruladıysa kapatılır, kritik/yüksek, karar atfı ve kullanıcı adımı hariç);
- karar ile ertelenmiş/kabul edilmiş risk (`deferred` + `D-…` atfı; kararı `vlad decision list --project <slug> --all --json` ile doğrula);
- kullanıcının açtığı ya da bir kullanıcı adımını bekleyen bulgu (ör. "kullanıcı teyidi/anahtar/hesap bekliyor").

## Adım 4 — Kayıt

1. Aynı sonuçlu bulguları **toplu** kapat (hepsi-ya-hiç; bir ID hatalıysa hiçbiri yazılmaz, önce düzelt):
   ```
   vlad finding set <id...> fixed --reason "bulgu-tarama <tarih>: <gerekçe + commit/dosya:satır>" [--by <görev>] --json
   vlad finding set <id...> wontfix --reason "bulgu-tarama <tarih>: <gerekçe>" --json
   ```
   Birleştirilenler: `vlad finding set <id...> wontfix --reason "yinelenen: F-…"`; kapatmadan önce hedef bulgunun hâlâ açık (open/deferred) olduğunu `vlad finding list` ile doğrula, hedef kapalıysa birleştirme yapma. Gerekçe bulgu dosyasının `## Kapanış` bölümüne yazılır.
2. Günlük: `vlad journal append` ile proje başına özet (kapanan sayı, sınıflar `fixed/wontfix/yinelenen`, kullanıcıya sorulanlar ve sonucu, kalanlar).
3. `vlad project refresh <slug>` (kartın açık bulgu bloğu; `finding set` zaten tazeler, doğrula).
4. `vlad kb commit "bulgu-tarama <tarih>: <özet>" --push`.

**Geri alma:** `vlad finding set <id> open` (`## Kapanış` geçmişi kalır).

## Kurallar

- Emin olmadığın bulgu `kalsın`; kapatmak için kanıt gerekir, kalması için gerekmez.
- Başlığı `tekrarlayan sınıf` geçen bulgulara (digest'in orta olarak kaydettiği, aynı hata sınıfının yinelemesi) öncelik ver: listede önce incele; ortak yardımcı çıkarıldıysa `kapat-fixed` kanıtı o commit'tir.
- Orta bulgu yalnız kullanıcı istediğinde taranır ve `wontfix`'i her zaman gridir.
- Kullanıcıya sonuçta kısa tablo ver: proje, taranan, otomatik kapanan (fixed/wontfix/yinelenen), sorulan, kalan.
