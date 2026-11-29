// vlad-read şema eşlik vektörleri (T20261128-22). Her vektör: { kind, data, ok } — ok = ajv (+ajv-formats) sonucu.
// Rust testi (native/vlad-read/src/schema.rs): validate_<kind>(data) Ok ⇒ ok === true; kapsam eşiği de orada.
// Tazelik: test/vlad-read/frontmatter-vectors.test.ts. Yeniden üretim: `node test/vlad-read/gen-schema-vectors.mjs`.
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

export const SCHEMA_VECTORS_FILE = fileURLToPath(new URL("../../native/vlad-read/testdata/schema-vectors.json", import.meta.url));
const SCHEMAS = fileURLToPath(new URL("../../schemas/", import.meta.url));

const DATES = [
  "2026-11-28T18:15:26+03:00", "2026-11-28T15:15:26Z", "2026-11-28T15:15:26.5Z", "2024-02-29T00:00:00-05:30",
  // ajv-formats (full) geçerli ama G dışı → ikili defer etmeli
  "2026-11-28t15:15:26z", "2026-11-28 15:15:26Z", "2016-12-31T23:59:60Z", "2026-11-28T15:15:26.1234Z", "2026-11-28T15:15:26+0300",
  "2026-11-28T15:15:26+03",
  // geçersiz
  "2026-02-30T00:00:00Z", "2026-11-28T25:00:00Z", "2026-11-28", "", "x",
];
const IDS = ["T20261128-22", "T20261128-123", "T2026112-22", "T20261128-2", "t20261128-22", "T20261128-22x", "T２0261128-22", " T20261128-22"];

const BASES = {
  task: {
    id: "T20261128-22", project: "vlad", title: "başlık", kind: "dev", state: "running", autonomy: "commit",
    created: "2026-11-28T18:15:26+03:00", updated: "2026-11-28T18:15:26+03:00",
  },
  finding: {
    id: "F-vlad-001", project: "vlad", severity: "yüksek", state: "open", source_task: "T20261128-22", title: "x",
    created: "2026-11-28T18:15:26+03:00", updated: "2026-11-28T18:15:26+03:00",
  },
  project: {
    slug: "vlad", name: "VLAD", path: "/Users/x/dev/vlad", stack: ["typescript"], status: "active", autonomy: "commit",
    last_activity: "2026-11-28T18:15:26+03:00", last_scanned: null,
  },
  role: { slug: "developer", title: "Senior Developer", kind: "executor", summary: "kod" },
  // src/kb/config.ts defaultConfig() — loadConfig `{...defaultConfig(), ...user}`'ı doğrular
  config: {
    roots: ["C:\\dev"], ignore: ["*-wt", "node_modules", "vlad"], defaultAutonomy: "commit", staleAfterHours: 6, launcher: "auto",
    worktreeDir: "{repo}-wt", projects: {},
  },
};

// config: kayan noktalı sayı yok (ikilinin JSON alt kümesi onları zaten defer eder; vektör dosyası da ikiliyle okunur)
const M = (extra = {}, agent = { port: 7777 }) => [{ name: "mac", os: "darwin", agent, ...extra }];
const CONFIG_VALUES = {
  roots: [[], ["C:\\dev"], [1], "x", [""], null], ignore: [[], ["a"], [1], null],
  defaultAutonomy: ["plan", "commit", "pr", "auto", null], staleAfterHours: [6, 1, 0, -1, "6", null],
  workerSilentMinutes: [1, 0, "1"], minFreeDiskGb: [20, 1, 0, -5, "20", null], hunterPath: ["/h", "", 1],
  maxParallel: [1, 4, 0, "2"], launcher: ["auto", "wt", "powershell", "cloud", "tmux", "terminal", "x"],
  worktreeDir: ["{repo}-wt", "", "/wt", 1, null], cloudKb: ["readonly", "inline", "x"],
  experiments: [{}, { ponytail: "ab" }, { ponytail: "x" }, { x: 1 }, null, []],
  workerAutoCompact: ["", "300k", "1.5M", "100000", "300K", "1.", ".5k", "300kk", "300 k", "300k\n", "１00k", 300],
  memoryDirs: [[], ["/m"], [""], [1]], kbDir: ["../vlad-kb", "", 1], kbRepo: ["iamhankaya/vlad-kb", "a/b/c", "a", "a.b/c_d-1", "a /b", "a/b\n", "ş/b"],
  monitor: [{ servers: [] }, {}, { servers: [{ id: "a", agent_url: "http://x", project: "p" }] }, { servers: [{ id: "A", agent_url: "http://x", project: "p" }] },
    { servers: [{ id: "0-a", agent_url: "https://x/y?z", project: "p", capacity_file: "c" }] }, { servers: [{ id: "-a", agent_url: "http://x", project: "p" }] },
    { servers: [{ id: "a", agent_url: "ftp://x", project: "p" }] }, { servers: [{ id: "a", agent_url: "http://x y", project: "p" }] },
    { servers: [{ id: "a", agent_url: "https://", project: "p" }] }, { servers: [{ id: "a", agent_url: "http://x\u00a0", project: "p" }] },
    { servers: [{ id: "a", agent_url: "http://x", project: "" }] }, { servers: [{ id: "a", agent_url: "http://x", project: "p", capacity_file: "" }] },
    { servers: [{ id: "a", agent_url: "http://x", project: "p", x: 1 }] }, { servers: [], x: 1 }, { servers: {} }, { servers: [1] }],
  brain: ["mac", "Mac", "1m", "", "m-1"],
  consoles: [[], [{ name: "tel" }], [{ name: "Tel" }], [{}], [{ name: "a", x: 1 }], "x", [1]],
  machines: [[], M(), M({}, { port: 80 }), M({}, { port: 65535 }), M({}, { port: 70000 }), M({}, { port: "7777" }), M({}, { port: 7777, host: "192.168.1.36" }),
    M({}, { port: 7777, host: "-x" }), M({}, { port: 7777, host: "" }), M({}, { port: 7777, bind: "0.0.0.0" }), M({}, { port: 7777, bind: "a b" }),
    M({}, {}), M({}, { port: 7777, x: 1 }), M({ os: "beos" }), M({ os: "linux", name: "Mac" }), [{ name: "mac", os: "darwin" }],
    M({ maxParallel: 0 }), M({ maxParallel: 2 }), M({ worktreeDir: "", roots: ["/r"], kbDir: "k" }), M({ worktreeDir: "/w", roots: ["/r"], kbDir: "k" }),
    M({ roots: [""] }), M({ kbDir: "" }), M({ gateEnv: { proj: { A_1: "x" } } }), M({ gateEnv: { proj: { "1A": "x" } } }), M({ gateEnv: { proj: { _a: "x", b: "y" } } }),
    M({ gateEnv: { proj: { A: 1 } } }), M({ gateEnv: { proj: "x" } }), M({ gateEnv: {} }), M({ gateEnv: [] }), M({ x: 1 }), "x", [1]],
  projects: [{}, { a: {} }, { a: { autonomy: "pr" } }, { a: { autonomy: "x" } }, { a: { x: 1 } }, { a: 1 }, [], null],
  extra: [1], __missing: [undefined],
};

const VALUES = {
  task: {
    id: IDS, project: ["vlad", "", 1], title: ["", "x", null], kind: ["dev", "research", "pipeline", "x", null],
    state: ["queued", "running", "blocked", "stalled", "awaiting_approval", "done", "failed", "cancelled", "Done"],
    autonomy: ["plan", "commit", "pr", "auto"], branch: [null, "vlad/T1", 3], worktree: [null, "/w", false], session_id: [null, "s", []],
    created: DATES, updated: DATES, error: [null, "e", 0], digested: [null, ...DATES, 5], role: [null, "developer", 1],
    parent: [null, ...IDS], depends_on: [[], ["T20261128-01"], ["x"], "T20261128-01", [1], null, ["T20261128-01", "T20261128-02"]],
    phase: [null, "uygulama", 2], report_file: [null, "r.md"], model: ["haiku", "sonnet", "opus", null, "fable", 1],
    model_reason: [null, "", "neden", 1], machine: [null, "mac", "Mac", "m-1", "1m", ""], machine_reserved: [null, ...DATES],
    launch_op: [null, "", "op"], experiment: [null, { ponytail: "on" }, { ponytail: "off" }, { ponytail: "x" }, {}, { ponytail: "on", x: 1 }, "on", []],
    last_green_gate: [null, { head: "a".repeat(40), target: "task", at: "x" }, { head: "A".repeat(40), target: "task", at: "x" },
      { head: "a".repeat(40), target: "integration", at: 1 }, { head: "a".repeat(39), target: "task", at: "x" }, { head: "a".repeat(40), target: "task" },
      { head: "a".repeat(40), target: "task", at: "x", y: 1 }, []],
    released_ops: [null, [], [{ machine: "mac", op: "o" }], [{ machine: "", op: "o" }], [{ machine: "mac" }], [{ machine: "mac", op: "o", x: 1 }], [1], {}],
    extra: ["x"], __missing: [undefined],
  },
  finding: {
    id: ["F-vlad-001", "F-vlad-1234", "F-a-b-1-123", "F-vlad-01", "F-Vlad-001", "F--001", "F-vlad-001-", "F-vlad-00a", "F-vlad-001\n"],
    project: ["vlad", "a-b", "Vlad", "", "a_b"], severity: ["kritik", "yüksek", "orta", "düşük", "bilgi", "yuksek", null],
    state: ["open", "deferred", "fixed", "wontfix", "closed"], source_task: IDS, title: ["", "x", 1], fixed_by: [null, ...IDS],
    created: DATES, updated: DATES, fixed: [null, ...DATES], extra: [1], __missing: [undefined],
  },
  project: {
    slug: ["vlad", "0x", "-a", "a_b", "A", ""], name: ["", "x", null], path: ["/p", 1], stack: [[], ["a"], [1], "a", ["", "b"]],
    status: ["active", "paused", "archived", "x"], autonomy: ["plan", "commit", "pr", "x"], repo: ["iamhankaya/vlad", "a/b/c", "a", "a.b/c_d-1", "a /b"],
    default_branch: ["main", ""], exposure: ["local", "network", "internet", "x"], gate: ["npm test", ""], skills: [[], ["a"], [""], [1]],
    machines: [["mac"], [], ["mac", "mac"], ["mac", "win"], ["Mac"], "mac"], local_only: [true, false, "true"], local_only_reason: ["r", 1],
    last_activity: [null, ...DATES], last_scanned: [null, ...DATES], extra: [1], __missing: [undefined],
  },
  role: {
    slug: ["developer", "a-1", "1a", "A", "", "a_b"], title: ["T", "", "a\"b", "çok\nsatır"], kind: ["advisory", "executor", "x"],
    summary: ["", "s", 1], skills: [[], ["a"], ["a\"b"], ["a`b"], [""], [1]],
    model: ["opus", "claude-opus-5-5", "x[1m]", "-x", "", "a b", "a.b_c"], extra: [1], __missing: [undefined],
  },
  config: CONFIG_VALUES,
};

function rng(seed) {
  return () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
}

export function buildSchemaVectors(Ajv, addFormats) {
  const out = [];
  for (const kind of Object.keys(BASES)) {
    const ajv = addFormats(new Ajv({ allErrors: true, strict: false }));
    const fn = ajv.compile(JSON.parse(readFileSync(`${SCHEMAS}${kind}.schema.json`, "utf8")));
    const push = (data) => out.push({ kind, data, ok: fn(data) });
    const base = BASES[kind];
    const props = Object.keys(VALUES[kind]);
    push(base);
    for (const p of props) for (const v of VALUES[kind][p]) {
      const d = { ...base };
      if (p === "__missing") continue;
      d[p] = v;
      push(d);
    }
    for (const r of Object.keys(base)) {
      const d = { ...base };
      delete d[r];
      push(d);
    }
    const rnd = rng(kind.length * 7919);
    for (let n = 0; n < 700; n++) {
      const d = { ...base };
      const muts = 1 + Math.floor(rnd() * 4);
      for (let m = 0; m < muts; m++) {
        const p = props[Math.floor(rnd() * props.length)];
        if (p === "__missing") {
          const keys = Object.keys(d);
          if (keys.length) delete d[keys[Math.floor(rnd() * keys.length)]];
          continue;
        }
        const vs = VALUES[kind][p];
        d[p] = vs[Math.floor(rnd() * vs.length)];
      }
      push(d);
    }
  }
  return out;
}

export function renderSchemaVectors(cases) {
  return "[\n" + cases.map((c) => JSON.stringify(c)).join(",\n") + "\n]\n";
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const { Ajv } = await import("ajv");
  const fm = await import("ajv-formats");
  const cases = buildSchemaVectors(Ajv, fm.default ?? fm);
  writeFileSync(SCHEMA_VECTORS_FILE, renderSchemaVectors(cases));
  console.log(`${cases.length} vektör (${cases.filter((c) => c.ok).length} geçerli) → ${SCHEMA_VECTORS_FILE}`);
}
