# Uygulama tasarım sistemi — uygulama planı

> **For agentic workers:** Bu planın 1–4. görevleri kod değil tasarım koşusudur; VLAD ana oturumu yürütür (Fable arka plan agent'ı + Artifact aracı). 5. görev medialog kod işidir ve `/delegate` ile ayrı görev olur; o görevin kendi planı orada yazılır.

**Goal:** Medialog pilotlu, koyu, tek vurgulu ortak tasarım iskeletini Design System sayfası olarak kurmak, pilot ekran varyantlarını çizmek, yöntemi skill'e çevirmek.

**Architecture:** Fable (arka plan agent'ı) referanslar + zevk özeti + paletten sistem HTML'i ve `tokens.json` taslağı üretir; VLAD bunu Design System türünden artifact olarak yayınlar. Onaydan sonra Fable aynı sistemle Design tuvalinde ekran varyantları çizer. Seçim ve `impeccable` denetiminden sonra yöntem skill olur, kod işi devredilir.

**Tech Stack:** Claude Artifact (Design System + Design türleri), Fable 5.2, medialog mobil (Expo/RN, `expo-font`).

**Spec:** `docs/superpowers/specs/2026-11-30-tasarim-sistemi-design.md`

## Global Constraints

- Yalnız koyu tema (medialog, 2026-11-30).
- Palet: `#09318D` (parlama/yüzey, yazı değil), `#FFFFFF` (yazı), `#FD91CC` (tek vurgu); türetilen tonlar gösterilir.
- Kontrast: gövde ≥ 4.5:1, büyük yazı/ikon ≥ 3:1.
- Yazı tipi: Türkçe karakterler zorunlu; Google Fonts/Fontshare lisansı.
- Efektler: yeni yerel bağımlılık yok (önceden üretilmiş görsel); `expo-linear-gradient` yalnız onayla; Skia yok.
- Referans görseller (`~/dev/tasarim-referanslar/2026-11-30/`) artifact'a ve repoya girmez.
- Fable yalnız bu tasarım koşularında; kod görevleri sonnet (D-vlad-096).

## Review Focus

- Uzun Türkçe başlık (ör. 60+ karakter film adı) kartta/başlıkta taşmadan kısalmalı — ekran koşusu istemine örnek veri olarak girer.
- Kapak yok / bozuk görsel — yer tutucu durum her kart varyantında çizilir.
- Boş liste, yükleniyor, hata durumları — pilot ekran başına en az biri çizilir.
- Büyük yazı boyutu (erişilebilirlik ölçeği) — sistem sayfasında yazı ölçeği 1.3× örneği gösterilir.
- Parlama arkasında yazı — kontrast ölçümü parlama üstündeki en kötü noktada yapılır.

---

### Görev 1: Sistem koşusu (Fable) ve Design System sayfası

- [ ] Design System türünden yeni artifact oluştur (`type_url`), tür talimatlarını oku.
- [ ] Fable agent'ına: referans klasörü, spec'in zevk + palet + kısıt bölümleri, tür talimatları, medialog ekran listesi. Çıktı: tür formatına uygun sistem dosyaları + `tokens.json` taslağı (scratchpad).
- [ ] VLAD kontrolü: kontrast oranlarını betikle ölç (tokens.json'daki her yazı/zemin çifti), Türkçe glif desteğini font sayfasından doğrula.
- [ ] Yayınla; bağlantıyı kullanıcıya telefona gönder. Beklenen: sayfa telefonda açılır, iskelet + repertuvar (medialog paleti) görünür.

### Görev 2: Kullanıcı onayı ve düzeltme turları

- [ ] Kullanıcı geri bildirimi → Fable düzeltme turu → yeniden yayın (aynı URL). Onay gelince `tokens.json` taslağı sabitlenir.

### Görev 3: Ekran koşusu (Fable) — Design tuvali

- [ ] Pilot ekran dosyalarından alan listesi çıkar: `(tabs)/index`, `content/[source]/[type]/[id]`, `(tabs)/lists` + `collections/[id]`, `stats`, `(tabs)/profile`.
- [ ] Design türünden yeni artifact; Fable ekran başına 2–3 varyant + Review Focus durumları.
- [ ] Yayınla, kullanıcı seçimi (karma serbest).
- [ ] Seçilenlerde `impeccable` denetimi; bulgular düzeltilir.

### Görev 4: Yöntemi skill'e çevir

- [ ] `superpowers:writing-skills` ile skill: girdiler, istem yapısı, kontrol listesi (kontrast, Türkçe, efekt sınırı, durumlar). Sonnet ile ikinci uygulama için kullanılabilir olmalı.

### Görev 5: Medialog uygulaması (`/delegate`, ayrı onay)

- [ ] Kapsam: `docs/design/mobile-v3/tokens.json`, `sync-tokens.mjs` v3 geçişi (onayla), `src/ui` bileşenleri, alt menü, 5 pilot ekran, fontlar; mevcut `contrast.ts` testleri yeşil.
