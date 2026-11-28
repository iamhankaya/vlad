import { describe, expect, it } from "vitest";
import { execTimeoutFor } from "../../src/approver/exec.js";
import { LIMITS } from "../../src/approver/types.js";
import { HUNTER_INSTALL_BUDGET_MS, HUNTER_STEP_TIMEOUT_MS } from "../../src/history/launchd.js";

// F-vlad-360: telefon onaylı yürütme süresi komutun manifest süre politikasından türer (en az LIMITS.execTimeoutMs).
describe("approver: yürütme zaman aşımı komut politikasından", () => {
  it("uzun komut (task gate) manifestin konsol süresini alır, 5 dk'ya kesilmez", () => {
    expect(execTimeoutFor(["task", "gate", "T1"])).toBe(31 * 60_000);
  });
  it("kısa/varsayılan komut en az LIMITS.execTimeoutMs alır", () => {
    expect(execTimeoutFor(["status"])).toBe(LIMITS.execTimeoutMs);
  });
  it("hunter install (cargo derleme + ilk dizin) 60 dk alır; adım süreleri bu bütçeye sığar (T20261128-09)", () => {
    expect(execTimeoutFor(["hunter", "install"])).toBe(HUNTER_INSTALL_BUDGET_MS);
    expect(HUNTER_INSTALL_BUDGET_MS).toBe(60 * 60_000);
    const steps = HUNTER_STEP_TIMEOUT_MS.cargo + HUNTER_STEP_TIMEOUT_MS.index + 4 * HUNTER_STEP_TIMEOUT_MS.short;
    expect(steps).toBeLessThan(HUNTER_INSTALL_BUDGET_MS);
    expect(execTimeoutFor(["hunter", "uninstall"])).toBe(LIMITS.execTimeoutMs);
    expect(execTimeoutFor(["memwatch", "install"])).toBe(LIMITS.execTimeoutMs);
  });
  it("bilinmeyen komut taban değere düşer", () => {
    expect(execTimeoutFor(["yok", "boyle"])).toBe(LIMITS.execTimeoutMs);
  });
});
