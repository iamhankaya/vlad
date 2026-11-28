import type { ConsoleDef, MachineDef } from "../fleet/types.js";
export type Autonomy = "plan" | "commit" | "pr";
export type TaskKind = "dev" | "research" | "pipeline";
export type TaskState =
  | "queued"
  | "running"
  | "blocked"
  | "stalled"
  | "awaiting_approval"
  | "done"
  | "failed"
  | "cancelled";
export type ProjectStatus = "active" | "paused" | "archived";
/** Who can reach the system: sizes the architect's `### Sistem tasarımı`. Unrelated to `local_only`. */
export type Exposure = "local" | "network" | "internet";
/** How a cloud worker gets its task text: clones vlad-kb read-only, or receives it inline in the prompt. */
export type CloudKb = "readonly" | "inline";
export type Launcher = "auto" | "wt" | "powershell" | "cloud" | "tmux" | "terminal";

/** kb/projects/<slug>.md frontmatter (spec 5.1) */
export interface ProjectCard {
  slug: string;
  name: string;
  path: string;
  stack: string[];
  status: ProjectStatus;
  autonomy: Autonomy;
  /** GitHub `owner/name` the cloud launcher works on; absent → no cloud launch. */
  repo?: string;
  /** Branch cloud phases start from outside a pipeline; absent → `master`. */
  default_branch?: string;
  /** Reach of the system (local | network | internet); asked from the user, never guessed from the stack. */
  exposure?: Exposure;
  /** Cannot run in the cloud (e.g. needs Windows); cloud launch fails with `local_only_reason`. */
  local_only?: boolean;
  local_only_reason?: string;
  /** Single gate command of the project (e.g. `scripts/gate.sh`); absent → no gate defined. */
  gate?: string;
  /** Repo skills (`.claude/skills`) workers of this project should load when they fit the task; named in the launch prompt, checked by `vlad audit skills`. */
  skills?: string[];
  /** Çalışanın koşabileceği makineler, sıra = tercih; yok → [brain]. */
  machines?: string[];
  last_activity: string | null;
  last_scanned: string | null;
}

/** kb/tasks/<id>.md frontmatter (spec 5.2) */
export type TaskModel = "haiku" | "sonnet" | "opus";

export interface TaskData {
  id: string;
  project: string;
  title: string;
  kind: TaskKind;
  state: TaskState;
  autonomy: Autonomy;
  branch?: string | null;
  worktree?: string | null;
  session_id?: string | null;
  created: string;
  updated: string;
  error?: string | null;
  /** When /digest processed the closing report of a done task. */
  digested?: string | null;
  /** roles/<slug>.md the task is done in (roles spec §5). */
  role?: string | null;
  /** Pipeline (çatı) task this phase belongs to (pipeline spec §5). */
  parent?: string | null;
  /** Tasks under the same parent that must be done before this one starts. */
  depends_on?: string[];
  /** Human-readable phase name (spec, plan, kabul, uygulama, doğrulama, …). */
  phase?: string | null;
  /** Repo file (relative path) holding this task's full closing report; a long report travels to dependants as summary + this path. */
  report_file?: string | null;
  /** Model this task's worker runs on; overrides the role's `model`. Absent → the role's, then the default. */
  model?: TaskModel | null;
  /** Why this task needs `model`; required for `opus`. */
  model_reason?: string | null;
  /** Yalnız `machines` tanımlıyken: görevin koştuğu makine, rezervasyon zamanı ve uzak launch opId'si (plan: belirsiz sonuç protokolü). */
  machine?: string | null;
  machine_reserved?: string | null;
  launch_op?: string | null;
  /** `task release --force` ile işçiye sorulmadan bırakılan launch op'ları: işçide başlamış olabilirler, makine erişilebilir olunca iptal edilir (F-vlad-150). */
  /** Uzak `task gate` yeşil koşusu (yalnız recordGreenGate yazar; çalışan yazamaz): merge öncesi dal ucuyla karşılaştırılır (F-vlad-139). */
  last_green_gate?: { head: string; target: "task" | "integration"; at: string } | null;
  released_ops?: { machine: string; op: string }[] | null;
  /** Kapanan ponytail A/B deneyinin (D-vlad-083) geçmiş görevlerdeki kol kaydı; yalnız `audit setup` `by_ponytail` okur, yeni görevde yazılmaz. */
  experiment?: { ponytail: "on" | "off" } | null;
}

export type FindingSeverity = "kritik" | "yüksek" | "orta" | "düşük" | "bilgi";
export type FindingState = "open" | "deferred" | "fixed" | "wontfix";

/** kb/findings/<id>.md frontmatter (findings spec §2) */
export interface FindingData {
  /** `F-<project>-NNN`, numbered per project. */
  id: string;
  project: string;
  severity: FindingSeverity;
  state: FindingState;
  /** Task whose report raised the finding. */
  source_task: string;
  title: string;
  /** Task that fixed it; only while `state` is `fixed`. */
  fixed_by?: string | null;
  created: string;
  updated: string;
  /** When the state became `fixed`. */
  fixed?: string | null;
}

export type IdeaState = "open" | "promoted" | "dropped";

/** kb/ideas/<id>.md frontmatter: an idea is not a finding (no severity, never in the card's open-findings block). */
export interface IdeaData {
  /** `I-<project>-NNN`, numbered per project. */
  id: string;
  project: string;
  title: string;
  state: IdeaState;
  /** Task or finding the idea came from; absent when entered by hand. */
  source?: string | null;
  /** Task that took the idea on; only while `state` is `promoted`. */
  promoted_task?: string | null;
  created: string;
  updated: string;
}

/** roles/<slug>.md frontmatter (roles spec §4) */
export interface RoleData {
  slug: string;
  title: string;
  kind: "advisory" | "executor";
  summary: string;
  /** Skills the role loads before starting (pipeline spec §8). */
  skills?: string[];
  /** Claude model the role's worker/agent runs on (`claude --model`, Agent `model`); absent → default. */
  model?: string;
}

/** kb/inbox/<ts>-<session_id>.json (spec 5.3) */
export interface InboxRecord {
  session_id: string;
  cwd: string;
  project: string | null;
  task_id: string | null;
  transcript_path: string | null;
  reason: string;
  ended: string;
  git: {
    branch: string | null;
    head: string | null;
    recent_commits: { sha: string; subject: string; date: string }[];
    changed_files: string[];
  } | null;
  excerpt: { role: "user" | "assistant"; text: string }[];
  user_message_count: number;
}

/** vlad.config.json (spec 4) */
export interface VladConfig {
  roots: string[];
  ignore: string[];
  defaultAutonomy: Autonomy;
  staleAfterHours: number;
  /** Minutes without a task-file update or transcript write before a local worker counts as silent (default 15). */
  workerSilentMinutes?: number;
  /** Free space (GB) of the worktree volume below which `vlad status` and the SessionStart summary warn (F-vlad-375); default 20. */
  minFreeDiskGb?: number;
  /** Max simultaneously `running` dev workers (all projects); absent → unlimited. */
  maxParallel?: number;
  launcher: Launcher;
  worktreeDir: string;
  /** kb checkout (relative to VLAD_HOME or absolute); default <home>/kb. */
  kbDir?: string;
  /** kb'nin GitHub deposu `owner/name` (T20261110-03; bulut `add_repo`, skill/README metinleri buradan okur); yoksa kb yalnız yerel. */
  kbRepo?: string;
  /** Cloud worker kb access; absent → `inline`. */
  cloudKb?: CloudKb;
  /** `claude --autocompact` for workers (e.g. "300k"); absent or "" → no flag. Range 100000–1000000 tokens. */
  workerAutoCompact?: string;
  /** Claude memory folders `vlad kb lint` also scans for stale notes (absolute or relative to VLAD_HOME); absent → skipped. */
  memoryDirs?: string[];
  projects: Record<string, { autonomy?: Autonomy }>;
  /** Çoklu makine (T20261101-19); hepsi isteğe bağlı: yoksa bugünkü davranış. `brain` machines içinde olmalı. */
  machines?: MachineDef[];
  brain?: string;
  consoles?: ConsoleDef[];
  /** hunter ikilisi (`vlad history`, T20261127-21); PATH'te yoksa kullanılır. Mutlak, `~/` ya da VLAD_HOME'a göre göreli. */
  hunterPath?: string;
  /** `vlad hunter install` için hunter kaynak reposu (varsayılan `~/dev/hunter`). Mutlak, `~/` ya da VLAD_HOME'a göre göreli. */
  hunterRepo?: string;
  /** spc köprüsü (`vlad monitor`, çatı T20261119-18): ajan listesi; sır yok (belirteç Keychain'de). */
  monitor?: { servers: { id: string; agent_url: string; project: string; /** Haftalık kapasite işi: spc checkout'undaki capacity.yaml mutlak yolu (yoksa sunucu kapasite işinden atlanır). */ capacity_file?: string }[] };
  /** Kapanan deney (D-vlad-083) için eski config dosyalarını reddetmemek üzere şemada tutulur; hiçbir kod okumaz. */
  experiments?: { ponytail?: "ab" };
}
