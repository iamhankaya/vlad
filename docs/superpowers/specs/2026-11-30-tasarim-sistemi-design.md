# Uygulama tasarım sistemi — tasarım belgesi

Tarih: 2026-11-30 · Durum: taslak (kullanıcı onayı bekliyor) · Pilot: medialog (mobil)

## Amaç ve neden

Kullanıcı kendi uygulamalarının ekranlarının çoğundan memnun değil. Hedef, uygulamalarının ortak bir tasarım iskeletiyle güzel ve tutarlı görünmesi. Marka ya da sosyal medya hesabı yok; iş yalnız uygulama ekranlarına yönelik. Sistem sıfırdan kurulur: mevcut ekranların görünüşü taşınmaz, mevcut ekranlar yalnız "hangi ekranlar var" listesi olarak kullanılır.

Kaynak: Ben'in Claude Fable 5.2 tasarım videosundaki akış (tasarım sistemi → Fable ile ilk koşu → skill'e çevirme → varyantlar → `impeccable` denetimi).

## Hedefler

1. Claude'un **Design System** artifact türünde (`https://claude.ai/artifact/5M7UeXXcx16TP3vzVFNDzd`) bir "ortak iskelet" sayfası: boşluk ölçeği, yazı ölçeği, köşe yuvarlaklığı, yüzey/katman kuralları, parlama efekti, bileşen kuralları (buton, kart, liste satırı, sekme, alt menü, form alanı, boş durum), erişilebilirlik kuralları.
2. Aynı sayfada **renk repertuvarı** bölümü: her palet adlı ve kontrast testli. İlk palet medialog'unki.
3. **Design** tuvalinde (`https://claude.ai/artifact/QKN21svewxgyPb6SYRqWnd`) medialog'un ana ekranlarının sisteme göre 2–3 varyantı; kullanıcı seçer.
4. Seçimden sonra medialog mobil koduna uygulama (ayrı görev, ayrı onay).
5. İlk Fable koşusunun yöntemi bir skill'e çevrilir; sonraki uygulamalar bu skill'le (sonnet) aynı sistemi uygular.

## Hedef dışı

- Açık tema (medialog için şimdilik yalnız koyu; kullanıcı 2026-11-30).
- Web (`apps/web`) — mobil oturduktan sonra ayrı iş.
- Marka, logo, pazarlama sitesi, sosyal medya görselleri.
- Diğer uygulamalar — medialog tamamlanınca skill ile.

## Anti-hedefler (teknik olarak çalışsa da başarısızlık sayılır)

- Mevcut medialog ekranlarının yeniden boyanmış hali gibi görünmesi.
- "Yapay zekâ yapımı" jenerik görünüm: her yerde mor gradyan, eşit kartlar, anlamsız ikonlar.
- Koyu zeminde okunmayan yazı (koyu mavi yazı rengi olarak kullanılmaz).
- Parlama/efektin her yere serpilmesi — ekran başına tek odak.

## Kullanıcının zevki (2026-11-30 seçimlerinden)

Seçilen örnekler — Refero: 8 ElevenReader (koyu kitaplık listesi), 68 Bond (siyah zemin, parlayan mavi bulut logo, kalın yazı), 69 (Not Boring) Camera (koyu, büyük kalın başlık, hap buton). Dribbble: D4 PUMPD fitness, D5 finans, D26 koşu panosu, D27 BREAK. sörf dükkânı, D38 Echo AI video, D42 GG oyun, D51 adım takibi. Görseller: `~/dev/tasarim-referanslar/2026-11-30/` (git dışı, 11 dosya).

Ortak çizgi:
- Koyu, katmanlı zemin (kömür/çok koyu gri; kartlar bir ton açık).
- Ekran başına tek parlak vurgu rengi, gerisi gri tonları.
- Büyük, kalın, sıkışık başlıklar; iri rakamlar ekranın odağı.
- Koyu zeminde ışık saçan tek nesne (Bond bulutu, D5 küp, D38 küre).
- Karanlığa yerleştirilmiş gerçek görsel (medialog'da film/kitap kapakları bu rolü üstlenir).
- Hap biçimli butonlar, sade alt menü, ince ayırıcılar.

## Medialog paleti (repertuvarın ilk paleti)

Kullanıcının seçtiği renkler: koyu mavi `#09318D`, saf beyaz `#FFFFFF`, sakız pembesi `#FD91CC`.

Önerilen roller (kullanıcıya sunuldu, itiraz gelmedi; ilk koşuda kontrastla doğrulanır):
- `#09318D` — parlama ve vurgulu yüzey (parlayan nesne, seçili kart zemini, arka plan ışığı). Yazı rengi değil.
- `#FD91CC` — tek vurgu: ana buton, seçili sekme, önemli rakam.
- `#FFFFFF` — birincil yazı ve ikincil buton.
- Nötr koyu zemin ve yüzey tonları sistemden gelir (Fable önerir).

## Yaklaşımlar

- **A) Önce sistem, sonra ekranlar** — Fable seçilen örneklerden iskeleti çıkarır, Design System sayfasını yazar, repertuvara medialog paletini koyar; sonra tuvalde ekran varyantları. + sistem baştan düzgün, sonraki uygulamalar hazır bulur; − ilk ekran geç görülür.
- **B) Önce ekranlar, sistem seçilenden** — + görerek seçme; − sistem medialog'a fazla biçilebilir.
- **C) Doğrudan kod** — seçenek görmeden kod değişir; reddedildi.

**Seçilen: A** (kullanıcı 2026-11-30: "A yolu ile devam et fable kullan").

## Akış

1. **Referanslar** `~/dev/tasarim-referanslar/2026-11-30/` altında (yapıldı, 2026-11-30).
2. **Sistem koşusu (Fable).** Girdi: referanslar, zevk özeti, medialog paleti, medialog ekran listesi (yalnız ad/işlev). Çıktı: Design System artifact sayfası (iskelet + repertuvar). Yazı tipleri sıfırdan seçilir (lisansı uygulamaya gömmeye uygun: Google Fonts/Fontshare); mevcut medialog fontları bağlayıcı değil.
3. **Kullanıcı onayı (sistem).** Telefonda görülebilir olmalı (artifact bağlantısı). Düzeltme turları.
4. **Ekran koşusu (Fable).** Design tuvalinde pilot ekranlar, ekran başına 2–3 varyant. Pilot ekranlar:
   - Ana sayfa `(tabs)/index`
   - İçerik detayı `content/[source]/[type]/[id]` (kapak + bilgiler)
   - Listeler/koleksiyonlar `(tabs)/lists`, `collections/[id]`
   - İstatistik `stats` (iri rakamlar)
   - Profil `(tabs)/profile`
5. **Kullanıcı seçimi**, gerekiyorsa karma ("3'ün başlığı + 1'in kartları").
6. **`impeccable` denetimi** seçilen ekranlarda (erişilebilirlik, hiyerarşi, kontrast).
7. **Skill'e çevirme.** Fable koşularının yöntemi (girdiler, istem yapısı, kontrol listesi) bir skill olarak yazılır; sonraki uygulamalarda sonnet kullanır.
8. **Uygulama (ayrı görev, `/delegate`).** Medialog `docs/design/mobile-v2/tokens.json` yerine yeni token dosyası (tek kaynak), `apps/mobile/scripts/sync-tokens.mjs` ile üretim, `src/ui` bileşenleri ve pilot ekranlar; sonra kalan ekranlar. Kodlama görevinde rol varsayılanı (sonnet, D-vlad-096).

## Kısıtlar

- Fable kullanımı kullanıcı onaylı (2026-11-30, bu iş için). Uygulama görevleri sonnet.
- Medialog mobil Expo/React Native; tema `apps/mobile/src/theme` (+ `contrast.ts` testleri), token tek kaynağı `docs/design/mobile-v2/tokens.json` (kullanıcıya ait; değiştirmek onayla).
- Kontrast: gövde yazısı ≥ 4.5:1, büyük yazı/ikon ≥ 3:1 (mevcut `contrast.ts` testleri sürer).
- Mac 16 GB: aynı anda en çok 4 çalışan.
- Artifact'lar özel; referans görseller üçüncü taraf, artifact'ta yalnız küçük referans olarak ya da hiç gösterilmez (tercih: gösterilmez, sistem kendi örnekleriyle anlatılır).

## Netleştirmeler (uygulayıcı kontrolünden; VLAD'ın kararı, kullanıcı itiraz edebilir)

- **Fable'ı kim koşar:** VLAD, arka plan agent'ı olarak (model `fable`). Agent HTML üretir; VLAD onu Artifact aracıyla yayınlar: sistem sayfası Design System türünden yeni bir artifact, ekranlar Design türünden yeni bir artifact. Mevcut tür bağlantıları şablondur, üzerine yazılmaz. Bağlantılar telefonda açılır (adım 3 ve 5).
- **Doğruluk kaynağı:** Tasarım aşamasında artifact sayfası esastır. Fable sistemle birlikte makine okunur bir `tokens.json` taslağı da üretir; sayfa ile dosya aynı değerleri taşır. Uygulama görevinde bu dosya `docs/design/mobile-v3/tokens.json` olarak eklenir. `mobile-v2` silinmez; `sync-tokens.mjs`'in v3'e çevrilmesi uygulama görevinin taslağında kullanıcı onayına sunulur. Kontrast testleri bu dosyaya karşı koşar.
- **Parlama efekti:** Medialog mobilde gradyan veya blur kütüphanesi yok (yalnız `expo-font`). Tercih edilen yol yeni yerel bağımlılık eklememek: parlamalar önceden üretilmiş PNG/WebP görseller olarak gelir. Gerekirse `expo-linear-gradient` eklenebilir; bu yeni APK derlemesi ister ve uygulama taslağında ayrıca belirtilir. Skia kullanılmaz. Varyantlar yalnız bu yollarla yapılabilecek efekt çizer.
- **Yazı tipleri:** Türkçe karakter (ğ, ş, ı, İ, ö, ü, ç) desteği zorunlu. Lisans gömmeye uygun olmalı (Google Fonts veya Fontshare). Fontlar `expo-font` ile yüklenir (zaten var).
- **Palet esnekliği:** Üç renk sabit girdidir. Sistem, parlama ve yüzey için bu renklerin açık/koyu tonlarını türetebilir (ör. `#09318D` kömür zeminde görünmezse daha parlak bir mavi tonu ışık rengi olur). Bu tonlar kullanıcıya sistem sayfasında gösterilir. İlk koşuda repertuvarda yalnız medialog paleti olur; diğerleri ileride eklenir.
- **Gerçek veri:** Ekran koşusu medialog'un gerçek alan ve durumlarını kullanır: uzun Türkçe başlıklar, kapak en-boy oranları (film posteri 2:3, kitap, dizi), boş, yükleniyor ve hata durumları. Kapaklar yer tutucu görsellerle, gerçek oranlarda çizilir. VLAD ekran koşusundan önce ilgili ekran dosyalarından alan listesini çıkarıp Fable'a verir.
- **Pilotta bitti tanımı:** İlk uygulama görevi tokenlar, `src/ui` bileşenleri, alt menü ve 5 pilot ekrandır. Alt menü sistem koşusunda tasarlanır. Kalan ekranların sırası pilot bittikten sonra kullanıcıya önerilir.
- **Referans görseller:** Üçüncü taraf görseller oldukları için repoya commit edilmez. Kalıcı ama git dışı bir klasöre kopyalanır: `~/dev/tasarim-referanslar/2026-11-30/`.

## Kullanıcıya bırakılanlar

- Sistem sayfası onayı (adım 3), ekran varyant seçimi (adım 5), uygulama görevinin taslak onayı ve merge/push onayları.

## Uygulayıcıya bırakılanlar

- Nötr ton değerleri, boşluk/yazı ölçeği sayıları, yazı tipi çifti, parlama efektinin teknik yapısı (RN'de gradyan/blur yolu), bileşen ayrıntıları — sistem sayfasında gerekçeli önerilir, kullanıcı onaylar.
