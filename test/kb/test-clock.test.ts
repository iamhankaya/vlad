import { afterEach, describe, expect, it } from "vitest";
import { readNow, TEST_NOW_ENV } from "../../src/kb/test-clock.js";

// T20261128-20 sözleşme: VLAD_TEST_NOW (epoch ms, yalnız ^[0-9]{1,15}$) — Rust native/vlad-read/src/env.rs parse_test_now ile aynı kural
describe("readNow (VLAD_TEST_NOW)", () => {
  const prev = process.env[TEST_NOW_ENV];
  afterEach(() => { if (prev === undefined) delete process.env[TEST_NOW_ENV]; else process.env[TEST_NOW_ENV] = prev; });

  it("uses the pinned epoch ms when the value is digits only", () => {
    process.env[TEST_NOW_ENV] = "1764338400000";
    expect(readNow().getTime()).toBe(1_764_338_400_000);
    process.env[TEST_NOW_ENV] = "0";
    expect(readNow().getTime()).toBe(0);
  });

  it("ignores every other value and falls back to the real clock", () => {
    for (const bad of ["", " 1", "1 ", "-1", "1e3", "0x10", "1.5", "1234567890123456", "１"]) {
      process.env[TEST_NOW_ENV] = bad;
      const before = Date.now();
      const t = readNow().getTime();
      expect(t, JSON.stringify(bad)).toBeGreaterThanOrEqual(before);
    }
    delete process.env[TEST_NOW_ENV];
    expect(Math.abs(readNow().getTime() - Date.now())).toBeLessThan(5_000);
  });
});
