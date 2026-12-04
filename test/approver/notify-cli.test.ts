import { chmodSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { Writable } from "node:stream";
import { Command } from "commander";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { registerNotify, type NotifyCliDeps } from "../../src/cli/groups/notify.js";
import { createKit } from "../../src/cli/kit.js";
import type { CliCtx } from "../../src/cli/ctx.js";
import { NtfyChannel } from "../../src/approver/ntfy.js";
import type { ChannelConfig } from "../../src/approver/types.js";
import { setSecretDirForTests } from "../../src/mode/token.js";
import { makeHome } from "../helpers.js";
import { IS_WIN } from "../support/platform.js";

class Exit extends Error { constructor(readonly code: number) { super(`exit ${code}`); } }
const TOPIC = "vlad-q-abcdefghijklmnopqrstuvwxyz";
const SERVER = "https://ntfy.gizli-sunucu.example/gizli-yol";
const channel: ChannelConfig = { v: 1, server: SERVER, requestTopic: TOPIC, createdAt: "2026-12-05T00:00:00Z" };
/** Çıktıda hiçbir koşulda geçmemesi gereken parçalar (topic, sunucu, yol, kanal dosyası). */
const SECRETS = [TOPIC, "gizli-sunucu", "gizli-yol", "channel.json"];

const cwd0 = process.cwd();
let root: string;
beforeEach(() => { root = makeHome(); process.chdir(root); setSecretDirForTests(join(root, "secret")); });
afterEach(() => { process.chdir(cwd0); setSecretDirForTests(null); vi.restoreAllMocks(); rmSync(root, { recursive: true, force: true }); });

interface Sent { url: string; init: RequestInit; body: Record<string, unknown> }
function fakeFetch(sent: Sent[], status = 200): typeof fetch {
  return (async (url: unknown, init: RequestInit) => {
    sent.push({ url: String(url), init, body: JSON.parse(String(init.body)) as Record<string, unknown> });
    return new Response("{}", { status });
  }) as typeof fetch;
}

async function cli(args: string[], deps: NotifyCliDeps = {}): Promise<{ code: number; out: string; err: string }> {
  const o: string[] = [], e: string[] = [];
  const sink = (b: string[]) => new Writable({ write(c, _e, cb) { b.push(String(c)); cb(); } });
  const ctx: CliCtx = { cliPath: join(root, "cli.js"), argv: ["node", "vlad", "notify", ...args], stdout: sink(o), stderr: sink(e), exit: (c) => { throw new Exit(c); }, env: {} };
  const program = new Command().name("vlad").exitOverride().configureOutput({ writeErr: () => undefined });
  registerNotify(program, createKit(ctx), deps);
  let code = 0;
  try { await program.parseAsync(ctx.argv); } catch (x) { if (x instanceof Exit) code = x.code; else throw x; }
  return { code, out: o.join(""), err: e.join("") };
}
const noSecrets = (r: { out: string; err: string }) => { for (const s of [...SECRETS, root]) expect(r.out + r.err).not.toContain(s); };
const run = (args: string[], sent: Sent[] = [], deps: NotifyCliDeps = {}) => cli(args, { channel: () => channel, fetch: fakeFetch(sent), ...deps });

describe("vlad notify: gönderim", () => {
  it("kanala tek POST; varsayılan başlık VLAD, öncelik 3, etiket robot, eylem düğmesi yok", async () => {
    const sent: Sent[] = [];
    const r = await run(["x"], sent);
    expect(r.code, r.out + r.err).toBe(0);
    expect(r.out).toBe("gönderildi\n");
    expect(sent).toHaveLength(1);
    expect(sent[0]!.url).toBe("https://ntfy.gizli-sunucu.example/");
    expect(sent[0]!.init.method).toBe("POST");
    expect(sent[0]!.init.redirect).toBe("error");
    expect(sent[0]!.init.headers).toEqual({ "content-type": "application/json" });
    expect(sent[0]!.body).toEqual({ topic: TOPIC, title: "VLAD", message: "x", priority: 3, tags: ["robot"] });
    noSecrets(r);
  });
  it("--title, --priority, --tag (tekrarlı) gövdeye geçer; --json {sent:true}", async () => {
    const sent: Sent[] = [];
    const r = await run(["Video hazır", "--title", "Render", "--priority", "5", "--tag", "tada", "--tag", "movie_camera", "--json"], sent);
    expect(r.code, r.out + r.err).toBe(0);
    expect(JSON.parse(r.out)).toEqual({ sent: true });
    expect(sent[0]!.body).toEqual({ topic: TOPIC, title: "Render", message: "Video hazır", priority: 5, tags: ["tada", "movie_camera"] });
    noSecrets(r);
  });
  it("zaman aşımı 10 sn", async () => {
    const spy = vi.spyOn(AbortSignal, "timeout");
    expect((await run(["x"])).code).toBe(0);
    expect(spy).toHaveBeenCalledWith(10_000);
  });
  it("kontrol/bidi karakterleri temizlenir; mesajda satır sonu \\n olarak kalır; emoji birleştirici korunur", async () => {
    const sent: Sent[] = [];
    const family = "\u{1F468}\u{200D}\u{1F467}";
    const r = await run([`a\u{1B}[31mb\u{0}\u{202E}\r\nc\td\u{2028}e ${family}`, "--title", "t\u{7}\u{2066}u\tv"], sent);
    expect(r.code, r.out + r.err).toBe(0);
    expect(sent[0]!.body).toMatchObject({ message: `a[31mb\nc d\ne ${family}`, title: "tu v" });
  });
  it("sınırlar dahil: 1000 karakter mesaj (emoji tek karakter), 120 başlık, 5 etiket, 32'lik etiket, öncelik 1", async () => {
    const sent: Sent[] = [];
    const tags = ["a".repeat(32), "b", "c-d", "e_f", "9"];
    const r = await run(["\u{1F600}".repeat(1000), "--title", "t".repeat(120), "--priority", "1", ...tags.flatMap((t) => ["--tag", t])], sent);
    expect(r.code, r.out + r.err).toBe(0);
    expect(sent[0]!.body).toMatchObject({ priority: 1, tags });
  });
});

describe("vlad notify: geçersiz girdi (hiç istek atılmaz)", () => {
  const cases: [string, string[], RegExp][] = [
    ["boş mesaj", [""], /mesaj boş/],
    ["yalnız boşluk/kontrol", [" \u{0}\r\n "], /mesaj boş/],
    ["yalnız görünmez karakter", ["\u{200D}\u{3164}\u{FE0F}\u{2800}"], /mesaj boş/],
    ["görünmez başlık", ["x", "--title", "\u{3164}\u{200D}"], /başlık boş/],
    ["uzun mesaj",["a".repeat(1001)], /mesaj en çok 1000/],
    ["uzun başlık", ["x", "--title", "t".repeat(121)], /başlık en çok 120/],
    ["boş başlık", ["x", "--title", " "], /başlık boş/],
    ["başlıkta LF", ["x", "--title", "a\nb"], /başlıkta satır sonu/],
    ["başlıkta CR", ["x", "--title", "a\rX-Header: 1"], /başlıkta satır sonu/],
    ["başlıkta U+2028", ["x", "--title", "a\u{2028}b"], /başlıkta satır sonu/],
    ["öncelik 0", ["x", "--priority", "0"], /öncelik 1-5/],
    ["öncelik 6", ["x", "--priority", "6"], /öncelik 1-5/],
    ["öncelik kesirli", ["x", "--priority", "2.5"], /öncelik 1-5/],
    ["öncelik boşluklu", ["x", "--priority", " 3"], /öncelik 1-5/],
    ["etiket büyük harf", ["x", "--tag", "Tada"], /etiket/],
    ["etiket boş", ["x", "--tag", ""], /etiket/],
    ["etiket virgüllü", ["x", "--tag", "a,b"], /etiket/],
    ["etiket CRLF", ["x", "--tag", "a\r\nb"], /etiket/],
    ["etiket uzun", ["x", "--tag", "a".repeat(33)], /etiket/],
    ["6 etiket", ["x", ...["a", "b", "c", "d", "e", "f"].flatMap((t) => ["--tag", t])], /en çok 5 etiket/],
  ];
  it.each(cases)("%s reddedilir", async (_n, args, re) => {
    const sent: Sent[] = [];
    const r = await run([...args, "--json"], sent);
    expect(r.code).toBe(1);
    expect(JSON.parse(r.err).error).toMatch(re);
    expect(r.out).toBe("");
    expect(sent).toEqual([]);
    noSecrets(r);
  });
});

describe("vlad notify: çalışan oturumu reddedilir (hiç istek atılmaz)", () => {
  const refused = async () => {
    const sent: Sent[] = [];
    const r = await run(["x", "--json"], sent);
    expect(r.code).toBe(1);
    expect(JSON.parse(r.err).error).toBe("çalışan oturumu telefon haberi gönderemez (vlad notify yalnız VLAD/ana oturum)");
    expect(r.out).toBe("");
    expect(sent).toEqual([]);
    noSecrets(r);
  };
  it("VLAD_TASK_ID tanımlı süreç", async () => {
    const saved = process.env.VLAD_TASK_ID; process.env.VLAD_TASK_ID = "T20261205-99";
    try { await refused(); } finally { if (saved === undefined) delete process.env.VLAD_TASK_ID; else process.env.VLAD_TASK_ID = saved; }
  });
  it("VLAD_TASK_ID silinse de çalışan worktree dizininden", async () => {
    const wt = join(root, "repo-wt", "T20261205-99");
    mkdirSync(wt, { recursive: true });
    process.chdir(wt);
    await refused();
  });
});

describe("vlad notify: ayrılmış başlıklar (onay/sonuç bildirimi taklidi)", () => {
  it.each([
    "VLAD onay", "VLAD onay: task set", "vlad ONAY", "VLAD sonuc: done", "VLAD sonuç", "vlad SONUÇ: done", "  VLAD sonuc", "VLAD  onay",
    "VLAD\tonay", "VLAD\u{A0}onay", "VL\u{200B}AD onay", "VLAD on\u{200D}ay", "\u{FF36}\u{FF2C}\u{FF21}\u{FF24} onay", "VLAD sonuc\u{327}",
  ])("%j reddedilir", async (title) => {
    const sent: Sent[] = [];
    const r = await run(["x", "--title", title, "--json"], sent);
    expect(r.code).toBe(1);
    expect(JSON.parse(r.err).error).toBe("ayrılmış başlık: 'VLAD onay' ve 'VLAD sonuç' ile başlayamaz");
    expect(sent).toEqual([]);
  });
  it.each(["VLAD", "VLAD render bitti", "Render: VLAD onay bekliyor", "onay"])("%j serbest", async (title) => {
    const sent: Sent[] = [];
    const r = await run(["x", "--title", title], sent);
    expect(r.code, r.out + r.err).toBe(0);
    expect(sent[0]!.body.title).toBe(title);
  });
});

describe("vlad notify: kanal", () => {
  const unconfigured = async (deps: NotifyCliDeps = {}) => {
    const sent: Sent[] = [];
    const r = await cli(["x", "--json"], { fetch: fakeFetch(sent), ...deps });
    expect(r.code).toBe(1);
    expect(r.out).toBe("");
    expect(sent).toEqual([]);
    noSecrets(r);
    return JSON.parse(r.err) as { error: string };
  };
  const secureDir = (p: string) => { mkdirSync(p, { recursive: true, mode: 0o700 }); chmodSync(p, 0o700); };
  const writeChannel = (text: string) => {
    secureDir(join(root, "secret")); secureDir(join(root, "secret", "approver"));
    const f = join(root, "secret", "approver", "channel.json");
    writeFileSync(f, text, { mode: 0o600 }); chmodSync(f, 0o600);
  };

  it("gizli dizin hiç yok → yapılandırılmamış, yol sızmaz", async () => {
    expect((await unconfigured()).error).toBe("bildirim kanalı yapılandırılmamış");
  });
  it("approver dizini var, kanal dosyası yok → yapılandırılmamış", async () => {
    secureDir(join(root, "secret"));
    expect((await unconfigured()).error).toBe("bildirim kanalı yapılandırılmamış");
  });
  it("approver'ın kanal dosyasından okur (monitor ile aynı yol)", async () => {
    writeChannel(JSON.stringify(channel));
    const sent: Sent[] = [];
    const r = await cli(["x"], { fetch: fakeFetch(sent) });
    expect(r.code, r.out + r.err).toBe(0);
    expect(sent[0]!.body.topic).toBe(TOPIC);
    noSecrets(r);
  });
  it("bozuk JSON: ayrıştırma hatası dosya içeriğini taşımaz", async () => {
    writeChannel(`{"requestTopic":"${TOPIC}" bozuk`);
    expect((await unconfigured()).error).toBe("bildirim kanalı okunamadı (ayar bozuk ya da izni güvensiz)");
  });
  // Windows'ta atlanır: 0700/0600 mod bitleri POSIX'e özgü
  it.skipIf(IS_WIN)("güvensiz izin → okunamadı, yol sızmaz", async () => {
    writeChannel(JSON.stringify(channel));
    chmodSync(join(root, "secret", "approver"), 0o755);
    expect((await unconfigured()).error).toBe("bildirim kanalı okunamadı (ayar bozuk ya da izni güvensiz)");
  });
  it("geçersiz sunucu adresi: adres sızmaz", async () => {
    const e = await unconfigured({ channel: () => ({ ...channel, server: "http://ntfy.gizli-sunucu.example" }) });
    expect(e.error).toBe("ntfy: sunucu adresi https olmali");
  });
});

describe("vlad notify: ağ hataları", () => {
  const leaky = `connect ECONNREFUSED ${SERVER}/${TOPIC}`;
  const fails = async (f: typeof fetch, deps: NotifyCliDeps = {}) => {
    const r = await cli(["x", "--json"], { channel: () => channel, fetch: f, ...deps });
    expect(r.code).toBe(1);
    expect(r.out).toBe("");
    noSecrets(r);
    return JSON.parse(r.err) as { error: string; details: string[] };
  };
  it.each([403, 429, 503])("HTTP %i → genel mesaj", async (status) => {
    expect(await fails(fakeFetch([], status))).toEqual({ error: `ntfy: yayin basarisiz (HTTP ${status})`, details: [] });
  });
  it("fetch hatası (mesaj/cause adres taşısa da) → genel mesaj", async () => {
    const f = (async () => { throw new TypeError(leaky, { cause: new Error(leaky) }); }) as typeof fetch;
    expect(await fails(f)).toEqual({ error: "ntfy: yayin basarisiz (ag hatasi)", details: [] });
  });
  it("zaman aşımı → genel mesaj, çıkış 1", async () => {
    // asla yanıt vermeyen sunucu: yalnız signal'le biter (aralık zamanlayıcısı olay döngüsünü açık tutar; AbortSignal.timeout unref'lidir)
    const hang = ((_u: unknown, init: RequestInit) => new Promise((_res, rej) => {
      const keep = setInterval(() => {}, 1000);
      init.signal!.addEventListener("abort", () => { clearInterval(keep); rej(init.signal!.reason); });
    })) as typeof fetch;
    expect(await fails(hang, { timeoutMs: 20 })).toEqual({ error: "ntfy: yayin basarisiz (zaman asimi)", details: [] });
  });
  it("metin kipinde de sır yok", async () => {
    const r = await run(["x"], [], { fetch: fakeFetch([], 500) });
    expect(r.code).toBe(1);
    expect(r.err).toBe("hata: ntfy: yayin basarisiz (HTTP 500)\n");
    noSecrets(r);
  });
});

describe("publishNotice geriye uyum", () => {
  it("yalnız başlık/mesaj: eski gövde ve 3 sn zaman aşımı", async () => {
    const sent: Sent[] = [];
    const spy = vi.spyOn(AbortSignal, "timeout");
    await new NtfyChannel(channel, fakeFetch(sent)).publishNotice({ title: "a", message: "b" });
    expect(sent[0]!.body).toEqual({ topic: TOPIC, title: "a", message: "b", priority: 3, tags: ["robot"] });
    expect(spy).toHaveBeenCalledWith(3_000);
  });
});
