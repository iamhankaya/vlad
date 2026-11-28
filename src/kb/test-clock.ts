/**
 * T20261128-20 (vlad-read sözleşmesi): TS ↔ Rust eşlik testleri için sabitlenebilir saat. `VLAD_TEST_NOW` yalnız
 * `^[0-9]{1,15}$` (epoch ms) ise kullanılır; başka her değer yok sayılır (gerçek saat). Kural Rust
 * `native/vlad-read/src/env.rs` `parse_test_now` ile aynıdır; yalnız salt okuma komutlarının (`task idle`, `status`)
 * handler başındaki "şimdi"si buradan alınır.
 */
export const TEST_NOW_ENV = "VLAD_TEST_NOW";

export function readNow(): Date {
  const v = process.env[TEST_NOW_ENV];
  return v !== undefined && /^[0-9]{1,15}$/.test(v) ? new Date(Number(v)) : new Date();
}
