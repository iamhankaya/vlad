import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Writable } from "node:stream";
import { Command } from "commander";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { registerHunter, type HunterCliDeps } from "../../src/cli/groups/hunter.js";
import { createKit } from "../../src/cli/kit.js";
import type { CliCtx } from "../../src/cli/ctx.js";
import type { HunterInstaller } from "../../src/history/launchd.js";
import { initKey, mintOpToken, mintToken, setSecretDirForTests } from "../../src/mode/token.js";
import { makeHome } from "../helpers.js";

// T20261128-09: `vlad hunter install|uninstall|status` — memwatch/monitor install deseni (çalışan reddi, yalnız macOS, TTY ya da telefon onayı VMT2).
class Exit extends Error { constructor(readonly code: number) { super(`exit ${code}`); } }

const cwd0 = process.cwd();
let home: string, tmp: string, saved: string | undefined, savedMode: string | undefined;
beforeEach(() => {
  home = makeHome(); process.chdir(home);
  tmp = mkdtempSync(join(tmpdir(), "vlad-hunter-cli-"));
  saved = process.env.VLAD_TASK_ID; delete process.env.VLAD_TASK_ID;
  savedMode = process.env.VLAD_MODE_TOKEN; delete process.env.VLAD_MODE_TOKEN;
  setSecretDirForTests(join(tmp, "secret"));
});
afterEach(() => {
  process.chdir(cwd0);
  rmSync(tmp, { recursive: true, force: true });
  setSecretDirForTests(null);
  if (saved !== undefined) process.env.VLAD_TASK_ID = saved; else delete process.env.VLAD_TASK_ID;
  if (savedMode !== undefined) process.env.VLAD_MODE_TOKEN = savedMode; else delete process.env.VLAD_MODE_TOKEN;
});

async function cli(args: string[], deps: HunterCliDeps = {}): Promise<{ code: number; out: string; err: string }> {
  const o: string[] = [], e: string[] = [];
  const sink = (b: string[]) => new Writable({ write(c, _e, cb) { b.push(String(c)); cb(); } });
  const ctx: CliCtx = { cliPath: join(tmp, "dist", "cli.js"), argv: ["node", "vlad", ...args], stdout: sink(o), stderr: sink(e), exit: (c) => { throw new Exit(c); }, env: {} };
  const program = new Command().exitOverride().configureOutput({ writeErr: () => undefined });
  registerHunter(program, createKit(ctx), { platform: "darwin", isTTY: () => true, repo: join(tmp, "hunter"), ...deps });
  let code = 0;
  try { await program.parseAsync(ctx.argv); } catch (x) { if (x instanceof Exit) code = x.code; else throw x; }
  return { code, out: o.join(""), err: e.join("") };
}

const fakeInstaller = (calls: unknown[]): HunterInstaller => ({
  install: async (c) => { calls.push(["install", c]); return ["cargo install", "launchctl bootstrap"]; },
  uninstall: async () => { calls.push(["uninstall"]); return ["launchctl bootout"]; },
  status: async () => ({ installed: true, running: true, detail: "çalışıyor", bin: "/h/.cargo/bin/hunter", watch: { running: true, pid: 7, lag_ms: 2100 } }),
});

describe("vlad hunter install / uninstall / status", () => {
  it("install: TTY yoksa, macOS dışında, çalışanda ve mod belirteci yokken reddeder; aksi hâlde repo yoluyla kurar", async () => {
    const calls: unknown[] = [];
    const inst = fakeInstaller(calls);
    expect((await cli(["hunter", "install"], { installer: inst, isTTY: () => false })).err).toContain("TTY");
    expect((await cli(["hunter", "install"], { installer: inst, platform: "linux" })).err).toContain("macOS");
    initKey();
    expect((await cli(["hunter", "install"], { installer: inst })).err).toContain("VLAD_MODE_TOKEN");
    process.env.VLAD_MODE_TOKEN = mintToken(60_000);
    process.env.VLAD_TASK_ID = "T20990101-01";
    try {
      const w = await cli(["hunter", "install"], { installer: inst });
      expect(w.code).toBe(1);
      expect(w.err).toContain("çalışan oturumu");
    } finally { delete process.env.VLAD_TASK_ID; }
    expect(calls).toEqual([]);
    const r = await cli(["hunter", "install", "--json"], { installer: inst });
    expect(r.code, r.err).toBe(0);
    expect(JSON.parse(r.out)).toMatchObject({ installed: true, steps: ["cargo install", "launchctl bootstrap"] });
    expect(calls).toEqual([["install", { repo: join(tmp, "hunter") }]]);
    calls.length = 0;
    expect((await cli(["hunter", "uninstall"], { installer: inst })).code).toBe(0);
    expect(calls).toEqual([["uninstall"]]);
  });

  it("telefon onayı yolu: TTY yokken yalnız bu argv'ye bağlı tek kullanımlık VMT2 geçer; başka argv'nin belirteci ve ikinci kullanım reddedilir", async () => {
    initKey();
    const calls: unknown[] = [];
    const inst = fakeInstaller(calls);
    const noTty = { installer: inst, isTTY: () => false };
    const argvSaved = process.argv;
    try {
      process.argv = ["node", "vlad", "hunter", "install"];
      process.env.VLAD_MODE_TOKEN = mintToken(60_000); // VMT1 (terminal belirteci) TTY'siz geçmez
      expect((await cli(["hunter", "install"], noTty)).err).toContain("TTY");
      process.env.VLAD_MODE_TOKEN = mintOpToken(["memwatch", "install"], 60_000);
      expect((await cli(["hunter", "install"], noTty)).err).toContain("argv uyuşmuyor");
      const tok = mintOpToken(["hunter", "install"], 60_000);
      process.env.VLAD_MODE_TOKEN = tok;
      const ok = await cli(["hunter", "install"], noTty);
      expect(ok.code, ok.err).toBe(0);
      expect(process.env.VLAD_MODE_TOKEN, "belirteç tüketilince ortamdan silinir").toBeUndefined();
      process.env.VLAD_MODE_TOKEN = tok;
      expect((await cli(["hunter", "install"], noTty)).err).toContain("zaten kullanıldı");
      expect(calls).toEqual([["install", { repo: join(tmp, "hunter") }]]);
    } finally { process.argv = argvSaved; }
  });

  it("çalışan geçerli VMT2 ile bile kuramaz", async () => {
    initKey();
    const calls: unknown[] = [];
    const argvSaved = process.argv;
    try {
      process.argv = ["node", "vlad", "hunter", "install"];
      process.env.VLAD_MODE_TOKEN = mintOpToken(["hunter", "install"], 60_000);
      process.env.VLAD_TASK_ID = "T20990101-01";
      const w = await cli(["hunter", "install"], { installer: fakeInstaller(calls), isTTY: () => false });
      expect(w.code).toBe(1);
      expect(w.err).toContain("çalışan oturumu");
      expect(calls).toEqual([]);
    } finally { process.argv = argvSaved; }
  });

  it("status: belirteçsiz salt okuma; servis ve watch durumu", async () => {
    initKey(); // mekanizma etkin; status yine belirteç istemez
    const j = JSON.parse((await cli(["hunter", "status", "--json"], { installer: fakeInstaller([]) })).out);
    expect(j).toMatchObject({ service: { installed: true, running: true }, watch: { running: true, pid: 7 } });
    const t = (await cli(["hunter", "status"], { installer: fakeInstaller([]) })).out;
    expect(t).toContain("servis: çalışıyor");
    expect(t).toContain("watch: çalışıyor (pid 7, gecikme 2100 ms)");
    const off = (await cli(["hunter", "status"], { installer: fakeInstaller([]), platform: "linux" })).out;
    expect(off).toContain("servis: bilinmiyor");
  });
});
