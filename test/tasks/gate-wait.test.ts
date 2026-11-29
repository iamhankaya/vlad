import { describe, expect, it } from "vitest";
import { gateWaiting, gateWaitingText } from "../../src/tasks/gate-wait.js";

const T = (id: string, extra: Partial<{ project: string; parent: string | null; state: string; kind: string; body: string }> = {}) =>
  ({ id, project: "p", parent: null, state: "awaiting_approval", kind: "dev", body: "", ...extra });
const machines = (slug: string): string[] => (slug === "p" ? ["mac", "windows"] : ["mac"]);

describe("gateWaiting (status --summary: bekleyen makine gate'i)", () => {
  it("son kapıdaki ≥2 makineli görevde eksik makineyi sayar (kendi makine hariç)", () => {
    const r = gateWaiting([T("a"), T("b")], machines, "mac");
    expect(r).toEqual({ windows: ["a", "b"] });
    expect(gateWaitingText(r)).toBe("2 görev windows gate'i bekliyor");
  });
  it("yeşil ya da ATLANDI satırı olan görev sayılmaz; satır başına çıpalı olmayan metin kanıt değil", () => {
    const green = "- 2026-11-29T10:00 Gate windows: yeşil abcdef1";
    const skipped = "- 2026-11-29T10:00 Gate windows: ATLANDI @ abcdef1 — kullanıcı onayı: x";
    const free = "kullanıcı dedi: Gate windows: yeşil abcdef1";
    const r = gateWaiting([T("a", { body: green }), T("b", { body: skipped }), T("c", { body: free })], machines, "mac");
    expect(r).toEqual({ windows: ["c"] });
  });
  it("faz görevi (parent dolu), awaiting_approval olmayan ve tek makineli proje sayılmaz; çatı satırı fazı kapsar", () => {
    const r = gateWaiting(
      [T("phase", { parent: "root" }), T("run", { state: "running" }), T("solo", { project: "q" }), T("root", { kind: "pipeline" })],
      machines, "mac",
    );
    expect(r).toEqual({ windows: ["root"] });
    const ok = gateWaiting([T("root", { kind: "pipeline", body: "- 2026-11-29T10:00 Gate windows: yeşil 1234567" })], machines, "mac");
    expect(ok).toEqual({});
  });
  it("hiç eksik yoksa metin boş", () => {
    expect(gateWaitingText({})).toBe("");
  });
  it("birden çok makine tek satırda, ada göre sıralı", () => {
    const m3 = () => ["mac", "windows", "linux"];
    expect(gateWaitingText(gateWaiting([T("a")], m3, "mac"))).toBe("1 görev linux gate'i bekliyor, 1 görev windows gate'i bekliyor");
  });
});
