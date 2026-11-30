---
name: tasarim-sistemi
description: Bir uygulamanın ekranlarını ortak tasarım sistemiyle (koyu + açık iskelet, uygulamaya özgü palet, Design System ve Design tuvali artifact'ları) yeniden tasarlama yöntemi. Kullan - kullanıcı "X'e de ortak tasarım sistemini uygula", "X'in ekranları kötü, medialog'daki gibi yap", "X için renk/palet seç", "ekran varyantları çiz", "tasarım sistemi" dediğinde ya da yeni bir uygulamanın görünümü ele alındığında.
---

# tasarim-sistemi — ortak sistemle uygulama tasarımı

Kullanıcının uygulamaları **tek bir ortak iskeleti** paylaşır: yüzeyler, yazı grileri, boşluk, yazı ölçeği, köşe, gölge, parlama ölçüleri, bileşen kuralları (README "Bileşenler"; 30'a yakın bileşen: Button, Card, ListRow, TabBar, Header, Sheet, Banner, Snackbar, Switch, Checkbox, Radio, SearchField, Avatar, PersonRow, ChatBubble, Composer, DatePicker, RatingPicker ...). İskeletin **iki modu** vardır: koyu ve açık; açık iskelet değerleri bütün uygulamalarda aynıdır (`<slug>-acik` temalarında yalnız palet değişir). Uygulamaya özgü olan **yalnız palettir**, her mod için ayrı (7 token: `accent`, `accent-pressed`, `accent-soft`, `on-accent`, `glow-deep`, `glow`, `glow-core`) ve README'deki "<uygulama>'da kullanım" bölümü. Yöntem medialog pilotunda (2026-11-30) kanıtlandı; tasarım belgesi `docs/superpowers/specs/2026-11-30-tasarim-sistemi-design.md` (vlad reposu).

Dört kural her adımı yönetir:

1. **İskelet çatallanmaz.** Yeni uygulama = mevcut Design System artifact'ına iki yeni renk teması (`<slug>`, `<slug>-acik`) + kullanım bölümü. Yeni sistem artifact'ı, uygulamaya özel bileşen kopyası, uygulamaya özel iskelet değeri (zemin, yüzey, yazı grisi) yok. Ekranda tek seferlik çizilen bir parça iki ekranda tekrar ediyorsa sisteme bileşen olarak eklenir (ajan → `build-tokens.mjs` FAIL 0 → yayın).
2. **Tasarım koşusu kod yazmaz.** Kod `/delegate` ile ayrı görevdir (sonnet), tasarım seçildikten sonra.
3. **Her ajan turundan sonra kendin çiz ve bak.** Ajan raporu tahmindir; kontrast betikle, görünüş JPG'ye bakarak doğrulanır.
4. **Kullanıcı telefondan okur.** Görsel = JPG (`SendUserFile`), sayfa = artifact bağlantısı. HTML galeri telefonda görünmez. `SendUserFile` yoksa: kendi çizimlerini (bileşen/ekran JPG'leri) tek bir özel artifact sayfasında göster; referans paftaları artifact'a konmaz, kullanıcıya JPG yollarını ver ve Mac'ten bakmasını iste.

**Rol bölümü:** Artifact aracını (read/publish), `SendUserFile`'ı, `vlad` CLI'ı ve kullanıcıyla konuşmayı **sen** (VLAD ana oturumu) yaparsın. Tasarım ajanları (`general-purpose`, model aşağıda) yalnız scratchpad'deki dosyaları yazar; artifact yayınlamaz, kb'ye yazmaz. Tür talimatlarını ajan görmez: artifact oluşturma/okuma yanıtındaki talimatı ve okuttuğu `artifact-type/reference/*.md` dosyalarını scratchpad'e kaydet, brief'te yolunu ver.

## Kaynaklar

| Ne | Nerede |
|---|---|
| Ortak sistem (Design System artifact'ı, doğruluk kaynağı) | `https://claude.ai/artifact/SKNfNETSfsf6kmeb1YHVDk` — önce `Artifact read` (`project/README.md`, `project/tokens.json`) |
| Design System türü (yalnız sistem yoksa) | `https://claude.ai/artifact/5M7UeXXcx16TP3vzVFNDzd` |
| Design tuvali türü (uygulama başına bir tuval) | `https://claude.ai/artifact/QKN21svewxgyPb6SYRqWnd` |
| Yardımcı betikler | bu skill'in `scripts/` klasörü (aşağıda) |
| Seçilmiş referans görseller (git dışı) | `~/dev/tasarim-referanslar/<tarih>-<slug>/` |

Tür talimatları (format.md, craft.md) artifact oluşturma/okuma yanıtıyla gelir; dosya biçimi için onları izle, buraya kopyalanmadı.

## Hazırlık: betikleri scratchpad'e kopyala

Scratchpad oturuma özeldir ve silinebilir; betikler oraya kopyalanır, çıktılar oraya yazılır:

```bash
W=<scratchpad>/tasarim-<slug>; mkdir -p $W && cp -R /Users/metehankaya/dev/vlad/.claude/skills/tasarim-sistemi/scripts $W/scripts
cd $W && PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD=1 npm i --no-save playwright@1.57.0
# tarayıcı: ~/Library/Caches/ms-playwright/chromium_headless_shell-*/ kendiliğinden bulunur; yoksa EXE=<headless shell yolu>
```

| Betik | İş | Geçme ölçütü |
|---|---|---|
| `node scripts/build-tokens.mjs <ds-dir> --out=contrast.md` | tokens.json → tokens.css + her palet için WCAG tablosu | son satır `FAIL 0`, çıkış 0 |
| `node scripts/font-glyphs.mjs "Aile:wght@700" ...` | Türkçe harfler (ğĞşŞıİöÖüÜçÇâîû) cmap'te var mı | hepsi `OK` |
| `node scripts/shot-previews.mjs <ds-dir> <out> --theme=<slug>` | bileşen önizlemelerini PNG'ye çizer | uyarı satırı yok |
| `python3 -I scripts/check-canvas.py <canvas-dir> <tokens.css>` | tuval dosyalarının yapı denetimi | çıkış 0 |
| `node scripts/render-canvas.mjs <canvas-dir> <out> <tokens.css> [Board..]` | artboard'ları JPG'ye çizer | `YATAY TAŞMA` yok |
| `node scripts/collect-refs.mjs refero\|dribbble <out> <sorgu..>` | referans ekran toplar, `items.json` yazar | — |
| `node scripts/contact-sheet.mjs <out-prefix> --list=items.json` ya da `<jpg..> --labels=".." --dark --cols=3` | numaralı/etiketli JPG pafta | — |

`<ds-dir>` = sistemin `project/` klasörünün yerel kopyası (artifact'tan `read` ile indir; scratchpad'deki eski kopyaya güvenme). Tuval çizerken tür sayfasının "doğrulama yapma" kuralı bu skill'de geçerli değildir: yerel çizim kullanıcının kalıcı isteğidir.

## Akış

Her kapıda kullanıcıya **tek mesaj**; onay gelmeden sonraki aşama başlamaz. Otopilot açıksa onaylı planın adımları sorulmadan yürür, ama seçimler (palet, varyant) yine kullanıcınındır.

### 0. Durum ve kapsam (sen, salt okuma)

- `vlad project status <slug> --json`, `vlad decision list --project <slug> --json`; uygulamanın ekran listesi (`app/` rotaları), mevcut tema dosyası, varsa kendi tasarım belgesi (`DESIGN.md` gibi).
- Ortak sistemi oku (artifact `read`). Medialog'un uygulama görevi bitmemiş olabilir: sistem yayınlanmış haliyle esastır.
- Kullanıcıya tek mesajda sor (yalnız gerçekten açık olanları):
  - **Kapsam:** (a) pilot: 3–5 ekran (ana ekran, bir detay, bir liste, bir rakam/özet ekranı, profil/ayarlar gibi), gerisi sonra; (b) toplu geçiş: pilot seçildikten sonra bütün ekranlar + durumları tek koşuda (adım 5b). Önerin pilot; kullanıcı "hepsini" derse toplu.
  - **Mevcut kimlik:** uygulamada kendi tasarım belgesi/renkleri varsa: "ortak sisteme geçilsin mi, mevcut kimlik palete mi taşınsın?" Seçim karar olarak kaydedilir (adım 7).
  - **Mod:** uygulamada tema seçeneği (Sistem/Koyu/Açık) varsa açık mod da tasarlanır; yoksa sor: "yalnız koyu mu, açık mod da mı?" Açık mod = ortak açık iskelet + bu uygulamanın açık paleti; iskelet değeri uygulamaya göre değişmez.
  - **Model:** tasarım ajanı varsayılan `sonnet`. `fable` yalnız kullanıcının açık izniyle: isteğinde "Fable kullan/kullanabilirsin" yazıyorsa izin budur (bu tasarım koşuları için; kod görevlerini kapsamaz), yoksa bu mesajda sor, varsayma. Model ajanın modelidir (`Agent` çağrısında `model`); ana oturumun modeli değişmez.
- Kullanıcı açık bir renk sevdiğini söylerse (krem, bej, beyazımsı) bunu zemin değeri diye okuma: iskeletin açık zemini sabittir; rengi vurgu tonu olarak öner, açık zemin isteniyorsa yukarıdaki mod sorusu geçerlidir.
- **Acele:** kullanıcı renk verdiyse referans toplamayı atla, pilotu 2–3 ekrana indir, varyantı ekran başına 2'ye indir. Kapılar (palet seçimi, varyant seçimi) atlanmaz; "bu akşam" = JPG + tuval bağlantısı, kod değil.

### 1. Zevk ve palet (sen)

Kullanıcı renk verse bile tek renk adı palet değildir. Kullanıcının renk fikri yoksa referansla seçtir:

1. `collect-refs.mjs` ile uygulamanın türüne uygun 8–14 sorgu (Refero `apps/search?query=`, Dribbble `search/<slug>`). Paftayı `contact-sheet.mjs` ile üret, ilk paftaya kendin bak (kırpma kaydı mı, yakın kopya var mı; yakın kopyaları çıkar).
2. JPG paftaları `SendUserFile` ile gönder: "Beğendiklerinin numaralarını yaz (renk, hava, düzen için)."
3. Seçilenleri `~/dev/tasarim-referanslar/<tarih>-<slug>/` altına kopyala. Referans görseller artifact'a, repoya, kb'ye **girmez**.
4. Seçimlerden 2–3 palet adayı türet (7 token). Kullanıcının verdiği renkler değişmeden bir role oturur (ör. `accent` ya da `glow-deep`); kömür zeminde görünmeyen renkten açık/koyu tonlar türetilir, bu gösterilir. Açık mod tasarlanacaksa her adayın açık hali de türetilir: açık zeminde `accent` çoğu zaman aynı rengin koyu tonudur (medialog: koyu `#FD91CC` → açık `#AD1066`); `on-accent` ve yazı kontrastı açık zeminde ayrıca ölçülür.

### 2. Tasarım belgesi

`brainstorming` ile kısa belge (`/Users/metehankaya/dev/vlad/docs/superpowers/specs/<tarih>-<slug>-tasarim.md`; push kullanıcı onayıyla): hedef, anti-hedefler ("yapay zekâ yapımı jenerik görünüm", her yere serpilmiş parlama, okunmayan yazı), kısıtlar (aşağıda), pilot ekranlar, seçilen referanslar, palet adayları. Kullanıcı onaylar.

**Değişmez kısıtlar:** ortak iskelet (koyu + açık mod; açık modda vurgulu kart, scrim ve parlama yüzeyleri "koyu ada" olarak koyu kalır); gövde yazısı ≥ 4,5:1, büyük yazı/ikon/anlamlı kenar ≥ 3:1; yazı tipleri Türkçe harfleri içerir ve gömülebilir lisanslıdır (Google Fonts/Fontshare); React Native'de efekt = önceden üretilmiş PNG/WebP (Skia yok, yeni yerel bağımlılık yok; `expo-linear-gradient` yalnız ayrı onayla, yeni APK ister); ekranda tek vurgu, tek parlama; alt menüde en çok 5 sekme.

### 3. Palet koşusu: adaylar yerelde (ajan → sen)

Ajana ver (brief): sistemin yerel kopyası, README "Yeni palet eklerken" maddeleri, palet adayları, uygulamanın ekran listesi (yalnız ad/işlev), uygulamanın "parlayan nesnesi" fikri, kısıtlar. Çıktı scratchpad'deki kopyaya:

- Her aday için `tokens.json` `color.themes`'e `{id:"<slug>-a"}`, `{id:"<slug>-b"}` ... ve 7 palet tokenına değer; açık mod varsa `{id:"<slug>-a-acik"}` ... (iskelet değerleri mevcut bir `*-acik` temasından aynen kopyalanır, yalnız 7 palet tokenı değişir). Mevcut temaların (medialog vb.) değerleri değişmez.
- README: repertuvar tablosuna sütun, "<uygulama>'da kullanım" bölümü (taslak).
- İskelet tokenı, bileşen kuralı ya da yazı tipi değişikliği **önerilebilir ama uygulanmaz**: bütün uygulamaları etkiler, kullanıcıya ayrı soru olur.

Sonra sen: `build-tokens.mjs` → `FAIL 0` (KALIR varsa ajana geri ver); her aday ve mod için `shot-previews.mjs --theme=<slug>-a` (ve `--theme=<slug>-a-acik`) → PNG'lere **bak** (vurgu tek mi, parlama görünür mü, butonda yazı okunuyor mu); aday başına bir JPG pafta (Button, Card, StatNumber, TabBar, Glow yeter) yap, `SendUserFile` ile gönder: "Hangi palet? Değişiklik varsa yaz."

### 4. Kullanıcı seçimi ve yayın (sistem)

Düzeltme turu → yeniden kontrast + yeniden bak → yeni pafta. Seçilen aday `<slug>` (ve `<slug>-acik`) adını alır, ötekiler silinir; **yer tutucu `ornek-turuncu` / `ornek-turuncu-acik` temaları** gerçek paletle değiştirilir (README'de böyle yazar). Yayından önce `build-tokens.mjs` eski ve yeni çıktısını karşılaştır: öteki temaların satırları aynı kalmalı.

**Yayın, seçimden sonra** (palet seçimi yayın onayı sayılır; ayrıca sorma), aynı artifact'a (`url` = ortak sistem): önce `read`; yalnız değişen dosyaları `files` ile gönder; `design-system.json` dizini en son ve yalnız değiştiyse. Yeni URL açma. Bağlantıyı kullanıcıya ver.

### 5. Ekran koşusu: Design tuvali (ajan → sen)

1. **Gerçek alanları önce çıkar** (sen ya da salt okuma ajanı): her pilot ekran dosyasından gösterilen alanlar, sayı biçimleri, durumlar (boş, yükleniyor, hata, çevrimdışı), en uzun gerçekçi Türkçe ad/başlık, görsel yoksa ne görünür. Harita, fotoğraf, kapak gibi gerçek içerik gerçek oranında yer tutucuyla çizilir; arayüz ona yer açar.
2. Uygulama başına **yeni** Design tuvali (`type_url` = Design türü, başlık "<uygulama> Ekranları"). Sistemi tür talimatına göre kur: `files` girdisi `project/ds/<ns>/tokens.json` ← `{artifact:<ortak sistem url>, path:"project/tokens.json"}` + `canvas.json` `designSystems` kaydı (`<ns>` = sistemin namespace'inin küçük harfli hali, ör. `ortaktasarim`); artboard'lar `data-theme="<slug>"`.
3. Ajan brief'i: alan listesi, onaylı palet, sistem README'si, kısıtlar, şu çıktı:
   - pilot ekran başına **2–3 varyant**, adlı yönler (ör. A Afiş / B Pano / C Işık), aynı gerçek veriyle;
   - ekran başına bir **Durumlar** artboard'ı: boş, yükleniyor, hata, en uzun Türkçe ad/başlık, görsel yok, büyük yazı 1,3×;
   - 390 px genişlik, ham hex yok (yalnız `var(--token)`), emoji yok.
4. Sen: artboard sayısı = pilot ekran × (varyant + 1 Durumlar) mı; `check-canvas.py` → 0; `render-canvas.mjs` → **her JPG'ye bak** (Bakış listesi). Sorun varsa ajana somut düzeltme listesi ver, tekrar çiz, tekrar bak.
5. Karşılaştırma paftası: ekran başına bir JPG (`contact-sheet.mjs ... --cols=3 --dark --labels="A · Afiş,B · Pano,C · Işık" --title="1. Ana sayfa"`) + bir Durumlar paftası. `SendUserFile` + tuval bağlantısı. Soru: "Her ekran için harf yaz; karma da olur (ör. 'B'nin başlığı + A'nın kartları')."
6. Karma seçilirse ajan karma artboard'u çizer; sen çizip bakar, eski/yeni yan yana pafta gönderirsin.
7. Çatışma çıkarsa (ör. 6. sekme gerekiyor, arama nereye) somut seçeneklerle soru: "Takvim sekme olsun, Arama başlıkta ikon olsun mu?"

### 5b. Toplu geçiş ve açık mod (kapsam "hepsi" ise)

Pilot seçimi ve denetimi bittikten sonra:

1. Kalan ekranları gruplara böl (ör. sosyal, sohbet, günlük/koleksiyon, giriş/ayarlar/sistem); grup başına bir ajan, **ortak bir ekran brief'i** (`ekran-brif.md`: seçilen pilot kalıpları, sekme düzeni, adlandırma, kopya sözlüğü) ve ayrı üretici betik (çakışma olmasın). En çok 4 ajan paralel. Birden çok yön mantıklı ekranlarda (takvim, akış, arama) 2 varyant, ötekilerde tek tasarım + Durumlar.
2. Birleştir, `check-canvas.py` → 0, hepsini çiz ve bak; varyant seçimini tek soruda topla.
3. Seçilenler için ikinci bağımsız denetim (adım 6). Bulguları ikiye ayır: **A** = sisteme eklenecek bileşen/kural (DS ajanı), **B** = ekran düzeltmeleri (pano ajanı); ikisi paralel. Bağlantılar (sekme → seçilen varyant, başlık butonları) B'ye girer.
4. **Açık mod:** önce 5–9 temsilî ekranın açık kopyası (`data-theme="<slug>-acik"`, ayrı klasör) → yan yana koyu/açık pafta → kullanıcı vurgu tonu ve kart/zemin farkını onaylar. Bütün ekranlar açık kopyalanmaz; uygulama README'deki açık mod kurallarını uygular.

### 6. Bağımsız denetim

Seçilen artboard'lar için ayrı bir ajan (`impeccable` skill'i, audit komutu; sonnet) — senin bulgularını vermeden, yalnız dosyaları ve sistem README'sini ver. Düzeltmeler seçilen görünümü korur. **Kullanıcının açıkça seçtiği bir şey** denetimde kural ihlali çıkarsa düzeltilmez; sistem README'sine kural istisnası olarak yazılır (ör. "vurgulu kartta `numeral-xl` serbest"). Sonra yine çiz ve bak: ajanın kaçırdığını sen yakalarsın.

### 7. Kayıt

- Kullanıcının ürün kararları (sekme sırası, hangi varyant, mevcut kimliğin akıbeti): `vlad decision add`.
- README "<uygulama>'da kullanım" bölümü seçilen ekranlara göre güncellenir, sistem yeniden yayınlanır (adım 3 yayın kuralı).
- `vlad kb commit "<özet>" --push`.

### 8. Uygulama (ayrı görev)

`/delegate` ile (rol `developer`/`designer`, model sonnet; opus yalnız kullanıcı isterse). Taslağa koy: ortak sistem ve tuval bağlantıları, seçilen artboard listesi, alan eşleşmesi, token tek kaynağı (uygulamada `tokens.json` + üretim betiği), yazı tipi dosyaları, parlama PNG'leri, `toLocaleUpperCase('tr-TR')`, kontrast testleri (her iki mod), mod başına parlama/scrim PNG'leri, "önce tokenlar + temel bileşenler + alt menü, sonra ekran dilimleri". Toplu geçişte ekranları dilimlere böl (ör. çekirdek sekmeler / sosyal+sohbet / günlük+koleksiyon / giriş+ayarlar), her dilim ayrı faz, arada UI denetimi. Yeni yerel bağımlılık gerekiyorsa yeni APK ve ayrı onay olarak belirt.

## Bakış listesi (her çizimden sonra, JPG'ye bakarak)

- En uzun ad/başlık sığıyor mu, kesiliyorsa düzgün mü (`…`, en çok N satır)? Kısa sözcükte büyük, uzun sözcükte küçük adım gerekiyorsa üçüncü yazı adımı ekle.
- Ekranda tek `accent` odağı ve tek parlama mı? Parlama üstünde/yanında yazı var mı?
- Alt menü ≤ 5 sekme; avatar boyutu değişince sekme etiketleri hizalı mı?
- Boş, yükleniyor, hata, görsel yok durumları çizildi mi; hata bir "Yeniden dene" eylemi taşıyor mu?
- Yatay taşma, üst üste binme, kesilen rakam var mı? Türkçe harfler (İ, ı, ğ) doğru fontla mı çıkmış?
- Açık modda: koyu ada (vurgulu kart, scrim, parlama) koyu mu kaldı, kart zeminden ayrışıyor mu, vurgu tek ton mu?

## Kırmızı bayraklar

| Düşünce | Gerçek |
|---|---|
| "Bu uygulamanın havası farklı, ayrı sistem/açık zemin yapayım" | Palet değişir, iskelet (iki moduyla) değişmez. İskelet değişikliği bütün uygulamaları etkiler: ayrı soru. |
| "Bu sheet/rozet bu ekrana özel, panoda çizeyim" | İki ekranda tekrar ediyorsa sistem bileşenidir; önce sisteme ekle. |
| "Açık modu bütün ekranlarda kopyalayayım" | Temsilî 5–9 ekran + README kuralları yeter. |
| "Acele var, sistem + ekranları tek koşuda yapayım" | Palet onayı ekranlardan önce gelir; acelede pilot ekran sayısını azalt, kapıyı atlama. |
| "Fable daha iyi çizer" | Fable yalnız kullanıcının açık izniyle. |
| "Ajan kontrast geçti dedi" | `build-tokens.mjs` çıktısı `FAIL 0` değilse geçmedi. |
| "Ajan görsele baktı, sorun yok dedi" | Kendin çiz, kendin bak. |
| "Referansları sistem sayfasında göstereyim" | Üçüncü taraf görsel; yalnız `~/dev/tasarim-referanslar/`. |
| "Varyantlar hazır, kodu da hızlıca yazdırayım" | Seçim + denetim + kayıt sonra `/delegate`; ayrı onay. |
| "Kullanıcı rengi söyledi, palet tamam" | 7 token + kontrast + aday gösterimi; renk bir role oturur. |
| "Durum ekranlarını uygulama görevinde çizerler" | Durumlar artboard'u tasarım koşusunun parçasıdır. |
| "HTML galeri hazırladım" | Telefonda görünmüyor; JPG pafta gönder. |
