# vlad-read sözleşmesi (T20261128-20)

Çatı T20261128-18, spec T20261128-19, karar D-vlad-094. `native/vlad-read`: eklenti yoklamalarının (claude-mods panel/events/autopilot) sık çağırdığı üç salt okuma yolunu Node açmadan cevaplayan Rust ikilisi. TS ile **bayt bayt** aynı stdout ve çıkış kodu verir; emin olmadığı her durumda `node <kod>/dist/cli.js` çalıştırır (defer).

Makine okunur sözleşme: `native/vlad-read/contract.json`. Bu belge onun açıklamasıdır; çelişirse JSON geçerlidir. Sözleşmeyi değiştirmek `vlad task ask` gerektirir.

## Kapsam

| Komut (argv CLI ile aynı) | TS kaynağı | Çağıran |
|---|---|---|
| `task list --json [--state a,b] [--project s] [--parent id] [--undigested] [--limit n]` | `src/cli/groups/task-list.ts` list | panel (`--parent`, pipeline başına), events/panel (`--state`, `status` yerine) |
| `task idle --json [--minutes n]` | `src/cli/groups/task-list.ts` idle, `src/tasks/liveness.ts` idleTasks | panel |
| `status --json --no-mark` | `src/cli/groups/status.ts`, `src/tasks/launch.ts` statusSummary | autopilot, events, panel |

Kapsam dışı: SessionStart (`status --summary --hook`, yazma yolu), `kb search`, `decision list`, her yazma yolu.

## Değişmez noktalar

1. **Argv alt kümesi** (`native/vlad-read/src/cli.rs`, tam ve testli). Bayraklar `--ad değer` ya da `--ad=değer`; yinelenen değerli bayrakta son kazanır. Bunların dışındaki her şey defer edilir: başka komut, konumsal argüman, kısa bayrak, `--help`, `--full`, `--fields`, `--summary`, `--hook`, `--no-mark`'sız status, `--json`'suz çağrı, boş ya da `-` ile başlayan değer, `--limit` için `^[1-9][0-9]{0,14}$` dışı, `--minutes` için `^(0|[1-9][0-9]{0,14})$` dışı, UTF-8 olmayan argv.
2. **Defer** (`src/defer.rs`):
   - Hedef `node <kod>/dist/cli.js <argv aynen>`. `<kod>`, ikilinin `canonicalize`'lı (symlink çözülmüş) `<kod>/dist/bin/vlad-read` konumundan bulunur; o `cli.js` yoksa son çare `VLAD_HOME/dist/cli.js`. `VLAD_HOME` veri kökü olabilir; cli.js'i belirlemez.
   - Unix'te `exec`, Windows'ta spawn + çocuğun çıkış kodu kırpılmadan (`process::exit`). Ortam olduğu gibi devredilir.
   - node: `VLAD_READ_NODE` ?? `node`. Çalıştırılamazsa stderr'e `vlad-read: node çalıştırılamadı: …` yazılır ve çıkış 127 olur.
   - Defer kararı stdout'a bayt yazılmadan verilir. Panik `catch_unwind` ile defer'e döner. `panic = "abort"` yasak.
   - `VLAD_READ_TRACE=1` → stderr'e tek satır: `vlad-read defer: <code>[: <ayrıntı>]` (ayrıntıdaki denetim karakterleri `\u{..}` kaçışıyla). Kodlar `contract.json` `defer.codes`'ta: argv, forward, config, kb, io, utf8, symlink, yaml, schema, time, role, mode, disk, emulator, record, panic, not_implemented, node.
3. **Ortam:** `VLAD_HOME`, `VLAD_KB_DIR`, `VLAD_MACHINE`, `VLAD_FORWARDED` TS ile aynı anlamda (boş değer yok sayılır). `VLAD_MACHINE` UTF-8 değilse kimlik belirsizdir → forward defer. Test saati `VLAD_TEST_NOW` yalnız `^[0-9]{1,15}$` (epoch ms) ise geçerli. TS tarafı `src/kb/test-clock.ts` `readNow()`; `task idle` ve yalnız `status --no-mark` kullanır (işaretlemeli status gerçek saatle çalışır: sızan değişken kb'ye sahte saatle yazdıramaz). Saat `statusSummary` → `staleSummaries(now)` → `projectStatus(slug, now)` boyunca tektir.
4. **Çok makine:** `machines` varsa ve bu makine beyin değilse ya da kimlik belirsizse üç komut da `forward` ile defer eder. Windows çalışanı bu yüzden hep TS yolundadır; crate yine de Windows'ta derlenir.
5. **Çıktı:**
   - `JSON.stringify` + `\n` (`src/json.rs`). Anahtar sırası ekleme sırasıdır, JS spread anlamı `Obj::set` ile kurulur. V8 dizin biçimli anahtarları (`"0"`, `"10"`) öne alır; böyle anahtar taşıyan kb/JSON nesnesi `record` ile defer eder. Sayılar yalnız tamsayı ve |n| ≤ 2^53−1. Kaçış kuralları json.rs başlığında.
   - `task list`: `{"tasks","warnings"}`. Satır alanları `taskListFields` (= TS `SHORT_FIELDS`, sabitlenmiş); frontmatter'da olmayan alan atlanır. İkili `warnings`'i hep `[]` yazar, çünkü herhangi bir dosya hatası defer'dir.
   - `task idle`: `{"minutes","tasks"}`, satırlar tam `taskIdleFields`.
   - `status`: üst anahtarlar `statusKeys` sırasıyla; `?` ile bitenler koşullu. `active` öğesi `{...data, role_model, effective_model, integration_worktrees?}`. Boş lint önbelleği `{"count":0,"byCode":{},"at":null}` (`head` yok).
6. **Yazma yok, kilit yok, ağ yok.** kb dosyalarının mtime ve boyutu değişmez (`test/vlad-read/contract.test.ts` TS yolu için sınar; kabul fazı ikili için de sınar).
7. **Şema sabitlemesi:** `schemas/task.schema.json` FNV-1a 64 özeti `src/schema.rs` `TASK_SCHEMA_FNV1A64`'te. Şema değişirse cargo testi kırılır; doğrulayıcı güncellenmeden şema değişemez.
8. **Bağımlılıklar:** yalnız `regex` ve `libc` (iskelette kapalı; uygulama fazı açar). `nix`, `serde` ve `serde_json` yasak (vitest testi denetler).

## Status alanları: kaynak ve defer kuralı

| Alan | TS kaynağı | Rust (cmd.rs) | Defer |
|---|---|---|---|
| counts, active, failed, undigested, oldestUndigested | `summaryReads` | `status` + `task::list_tasks/model_info/integration_worktrees` | bir dosya bile hatalı → io/yaml/schema/symlink/utf8 |
| newlyStalled | `--no-mark` → `[]` | sabit | — |
| inbox | `countInbox` | `status_inbox` | şüpheli kayıt → record |
| openSevereFindings | `countOpenSevere` | `status_open_severe` | bulgu şeması belirsiz → record/schema |
| mode | `modeLine` | `status_mode` | imzalı gece penceresi ya da keyState belirsiz → mode |
| pendingDigest | `countPending` (hata → 0) | `status_pending_digest` | record |
| staleSummaries | `staleSummaries` → `projectStatus().summary` | `status_stale_summaries` | record/time |
| kbDirty | `kbDirtyOnWorker` | yazılmaz (worker zaten forward) | forward |
| kbLint | `readLintCache` | `status_kb_lint` | record |
| diskWarning | `diskWarning(cfg, {scan: true})` | `status_disk` (statvfs) | eşik altı ya da ölçülemedi → disk |
| emulatorWarning | `emulatorWarning` (`ps`) | `status_emulator` | emülatör adayı var ya da ps okunamadı → emulator |

## Dosyalar ve faz sahipliği

- **Sözleşme (bu faz, değişmez):**
  - `native/vlad-read/contract.json`
  - `native/vlad-read/src/{cli,defer,env,json}.rs` (cli ve defer tam; env'deki `parse_iso_ms` ile json'daki `parse` gövdeleri uygulamanın)
  - imzalar: `src/{paths,kb,frontmatter,schema,task,cmd}.rs`
  - `src/kb/test-clock.ts`
  - `src/cli/groups/task-list.ts` `export SHORT_FIELDS`
  - `scripts/build-native.mjs` girdisi
  - `package.json` `test:native`'de vlad-read cargo testi
  - testler: `test/vlad-read/contract.test.ts`, `test/kb/test-clock.test.ts`
- **Uygulama (T20261128-22):**
  - `NotImplemented` gövdeleri; `#![allow(dead_code)]`'u kaldırır.
  - `Cargo.toml`'da regex/libc'yi açar, `Cargo.lock`'u `cargo generate-lockfile` ile yeniden üretir.
  - İmza değişikliği gerekirse sorar.
- **Kabul (T20261128-21):**
  - `scripts/vlad-read-diff.mjs`: üretilmiş kb dünyaları (≥2000 tohumlu vaka), `--real-kb` (mtime/size özeti), defer trace denetimi, `--bench`.
  - `test:native`'e `build:native vlad-read` + diff koşusu ekler.
  - Senaryolar S1–S15 (spec) ve status alanları için genişletme: tablodaki her defer satırı için en az bir vaka.
- **Paylaşılan kayıt satırları:** `test/buckets.json`'da `test/kb/test-clock.test.ts` (unit) ve `test/vlad-read/**/*.test.ts` (process). Başka faz yeni test dizini açarsa kendi satırını ekler.

## Bilinen sınırlar (açık nokta)

- Rust config şema doğrulaması yapmaz (`loadConfig` ajv). Şemaya uymayan config'te TS hata verirken ikili cevap verebilir. Eşlik testleri geçerli config ile koşar.
- Gece modunda (imzalı pencere) `status` defer eder (HMAC ilk aşamada taşınmıyor). Otopilot gecelerinde `status` kazancı yok; `task list`/`idle` etkilenmez.
- `listMdFiles` sırası JS UTF-16 karşılaştırmasıdır. Rust bayt sırası yalnız BMP dışı/özel alan karakterlerinde ayrışır. Uygulama UTF-16 anahtarıyla karşılaştırır.
