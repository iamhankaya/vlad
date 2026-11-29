import { describe, expect, it } from "vitest";
import { gateWaiting, gateWaitingText, type GateWaitDeps } from "../../src/tasks/gate-wait.js";

const T = (id: string, extra: Partial<{ project: string; parent: string | null; state: string; kind: string; body: string }> = {}) =>
  ({ id, project: "p", parent: null, state: "awaiting_approval", kind: "pipeline", body: "", ...extra });
const HEAD = "abcdef1234567890abcdef1234567890abcdef12";
const deps = (over: Partial<GateWaitDeps> = {}): GateWaitDeps => ({
  machinesOf: (slug) => (slug === "p" ? ["mac", "windows"] : ["mac"]),
  ranOn: () => "mac",
  headOf: () => HEAD,
  ...over,
});
const green = (m: string, sha: string) => `- 2026-11-29T10:00 Gate ${m}: yeşil ${sha}`;

describe("gateWaiting (status --summary: bekleyen makine gate'i)", () => {
  it("son kapıdaki ≥2 makineli pipeline çatısında eksik makineyi sayar (gate'i koşan makine hariç)", () => {
    const r = gateWaiting([T("a"), T("b")], deps());
    expect(r).toEqual({ windows: ["a", "b"] });
    expect(gateWaitingText(r)).toBe("2 görev windows gate'i bekliyor");
  });
  it("research, tek görev, faz, awaiting_approval olmayan ve tek makineli proje sayılmaz (close yalnız çatıda durur)", () => {
    const r = gateWaiting(
      [T("res", { kind: "research" }), T("solo", { kind: "dev" }), T("phase", { parent: "root" }), T("run", { state: "running" }), T("one", { project: "q" }), T("root")],
      deps(),
    );
    expect(r).toEqual({ windows: ["root"] });
  });
  it("gate'lenecek commit'e bağlı yeşil satır kapatır; bayat sha kapatmaz", () => {
    expect(gateWaiting([T("a", { body: green("windows", HEAD.slice(0, 7)) })], deps())).toEqual({});
    expect(gateWaiting([T("a", { body: green("windows", HEAD) })], deps())).toEqual({});
    expect(gateWaiting([T("a", { body: green("windows", "1111111") })], deps())).toEqual({ windows: ["a"] });
  });
  it("onaylı ATLANDI aynı commit için kapatır; geçmiş commit'in ATLANDI satırı kapatmaz", () => {
    const sk = (sha: string) => `- 2026-11-29T10:00 Gate windows: ATLANDI @ ${sha} — kullanıcı onayı: x`;
    expect(gateWaiting([T("a", { body: sk(HEAD.slice(0, 12)) })], deps())).toEqual({});
    expect(gateWaiting([T("a", { body: sk("222222222222") })], deps())).toEqual({ windows: ["a"] });
  });
  it("satır başına çıpalı olmayan serbest metin kanıt değil", () => {
    expect(gateWaiting([T("a", { body: `kullanıcı dedi: Gate windows: yeşil ${HEAD}` })], deps())).toEqual({ windows: ["a"] });
  });
  it("uzak pin: gate'i koşan makine (pin) hariç tutulur, beyin makinesi beklenir", () => {
    const r = gateWaiting([T("a")], deps({ ranOn: () => "windows" }));
    expect(r).toEqual({ mac: ["a"] });
  });
  it("gate makinesi belirsizse (self=null, pin yok) not basılmaz", () => {
    expect(gateWaiting([T("a")], deps({ ranOn: () => null }))).toEqual({});
  });
  it("head okunamazsa (uzak pin) herhangi bir sha'lı yeşil satır sayılır", () => {
    expect(gateWaiting([T("a", { body: green("windows", "1111111") })], deps({ headOf: () => null }))).toEqual({});
  });
  it("hiç eksik yoksa metin boş; birden çok makine ada göre sıralı", () => {
    expect(gateWaitingText({})).toBe("");
    const m3 = deps({ machinesOf: () => ["mac", "windows", "linux"] });
    expect(gateWaitingText(gateWaiting([T("a")], m3))).toBe("1 görev linux gate'i bekliyor, 1 görev windows gate'i bekliyor");
  });
});
