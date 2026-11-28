import { existsSync } from "node:fs";
import { join } from "node:path";
import { listFindingsWithWarnings, SEVERITIES, UNRESOLVED } from "../findings/store.js";
import { countOpenIdeas } from "../ideas/store.js";
import { getSection, isDecisionExpired, kbPaths, listDecisions, nowIso, readDoc, setSection, validate, writeDoc } from "../kb/index.js";
import type { DecisionRecord, ProjectCard } from "../kb/index.js";
import { withReadSnapshot } from "../kb/snapshot.js";
import { getTask, listTasksWithWarnings } from "../tasks/store.js";
import type { Task } from "../tasks/store.js";
import { listProjects } from "./store.js";

const SUMMARY = "## Durum özeti";
const AS_OF = /^_Güncel: (.+)_$/;
/** ~1000 tokens of Turkish prose; longer summaries defeat the purpose of a short status. */
const MAX_SUMMARY_CHARS = 6000;
const CLOSED = ["done", "cancelled"];
/** The summary counts as `bayat` only when it is older than this many hours AND more than STALE_MIN_NEWER records are newer (T20261126-08: a single update used to flag it at once). */
const STALE_AFTER_HOURS = 24;
export const STALE_MIN_NEWER = 5;
/** Keeps the status near the ~1000 token target on projects with hundreds of records. */
const LIST_MAX = 15;
const LISTED_SEVERITIES = ["kritik", "yüksek", "orta"];

export interface ProjectStatus {
  slug: string;
  status: string;
  last_activity: string | null;
  gate: string | null;
  summary: {
    /** yok: no section; bayat: no timestamp, or older than 24 h with more than 5 records newer than `as_of`; güncel: otherwise (`newer` lists records after `as_of` either way) */
    state: "yok" | "güncel" | "bayat";
    as_of: string | null;
    newer: string[];
    text: string | null;
    chars: number;
  };
  tasks: {
    counts: Record<string, number>;
    active: { id: string; state: string; kind: string; phase: string | null; title: string; updated: string }[];
    last_done: { id: string; title: string; updated: string } | null;
  };
  findings: {
    /** open + deferred, per severity */
    counts: Record<string, number>;
    /** kritik/yüksek/orta only, at most LIST_MAX (the full list: `vlad finding list`) */
    open: { id: string; severity: string; state: string; title: string }[];
  };
  /** idea store (kept out of the findings counts and the card's open-findings block) */
  ideas: { open: number };
  decisions: {
    total: number;
    /** newest LIST_MAX valid decisions (the full list: `vlad decision list --project`) */
    recent: (Pick<DecisionRecord, "id" | "date" | "title"> & { until?: string; /** `--until` has passed: still geçerli on paper, review it */ expired?: true })[];
    /** ids of valid decisions whose `--until` has passed (all of them, not just the recent ones) */
    expired: string[];
  };
}

function cardOf(slug: string): { file: string; data: ProjectCard; body: string } {
  const file = join(kbPaths().projects, `${slug}.md`);
  if (!/^[a-z0-9-]+$/.test(slug) || !existsSync(file)) throw new Error(`proje kartı bulunamadı: ${slug}`);
  return { file, ...readDoc<ProjectCard>(file) };
}

/** Writes the card's `## Durum özeti` section (replacing it); the first line records how far the summary is current. */
export function setProjectSummary(slug: string, text: string, asOf: Date = new Date()): string {
  const { file, data, body } = cardOf(slug);
  const clean = text.replace(/\r\n/g, "\n").trim();
  if (!clean) throw new Error("özet boş olamaz");
  if (clean.split("\n").some((l) => /^## /.test(l))) throw new Error("özette `## ` başlık satırı olamaz (kartın bölümünü böler)");
  if (clean.length > MAX_SUMMARY_CHARS) throw new Error(`özet çok uzun: ${clean.length} > ${MAX_SUMMARY_CHARS} karakter (~1000 token)`);
  validate("project", data);
  const stamp = nowIso(asOf);
  writeDoc(file, data, setSection(body, SUMMARY, `_Güncel: ${stamp}_\n\n${clean}`));
  return stamp;
}

export interface StaleSummary { slug: string; state: "yok" | "bayat"; /** records newer than the summary (capped at 20, like `ProjectStatus.summary.newer`) */ newer: number }

/** Active projects whose `## Durum özeti` is bayat or yok (paused/archived cards and unreadable ones are skipped). */
export function staleSummaries(now: Date = new Date()): StaleSummary[] {
  const out: StaleSummary[] = [];
  for (const p of listProjects()) {
    if (p.status !== "active") continue;
    try {
      const { state, newer } = projectStatus(p.slug, now).summary;
      if (state !== "güncel") out.push({ slug: p.slug, state, newer: newer.length });
    } catch { /* an unreadable record must not take the startup summary down */ }
  }
  return out;
}

export function staleSummaryText(list: StaleSummary[]): string {
  return list.map((x) => (x.state === "yok" ? `${x.slug} (özet yok)` : `${x.slug} (${x.newer >= 20 ? "20+" : x.newer} kayıt)`)).join(", ");
}

/** `task set <id> done` follow-up: is the project's `## Durum özeti` stale now that this task closed? `null` = cannot tell (no/unreadable card). */
export function doneSummaryNote(task: Task): { summaryStale: boolean | null; warnings: string[] } {
  let state: ProjectStatus["summary"]["state"];
  let behind: boolean;
  try { const s = projectStatus(task.data.project).summary; state = s.state; behind = s.newer.length > 0; } catch { return { summaryStale: null, warnings: [] }; }
  // per-task question ("does the summary cover this task?"): no age/count threshold, any newer record counts
  if (state === "güncel" && !behind) return { summaryStale: false, warnings: [] };
  return { summaryStale: true, warnings: [`${task.data.project} proje özeti bu görevi kapsamıyor (${state === "yok" ? "özet yok" : "özetten sonra kayıt eklendi"}): /digest ${task.data.id} ile özeti güncelle`] };
}

/** `task digested` follow-up: the summary of the task's project (the umbrella's for a phase) predates the task's done time (`updated`). `null` = covered, paused/archived project or unreadable card. */
export function digestSummaryWarning(task: Task): string | null {
  try {
    const slug = task.data.parent ? getTask(task.data.parent).data.project : task.data.project;
    if (cardOf(slug).data.status !== "active") return null;
    const { as_of } = projectStatus(slug).summary;
    if (as_of && Date.parse(as_of) >= Date.parse(task.data.updated)) return null; // as_of == updated: covered
    if (as_of && !Number.isFinite(Date.parse(as_of))) return null; // unreadable stamp: cannot tell
    return `özet bu görevi kapsamıyor: ${slug} (${as_of ? `özet ${as_of}` : "özet yok"}): /digest adım 5b (proje özeti) atlanmış; özeti yaz`;
  } catch { return null; }
}

/** Opening warning for done tasks that /digest has not processed ("" when none). */
export function undigestedNote(count: number, oldest: string | undefined | null): string {
  return count > 0 ? `${count} done görev digest edilmedi${oldest ? ` (en eski: ${oldest})` : ""}` : "";
}

/** Counts, open records and valid decisions come from the records; only the narrative comes from the card. */
export function projectStatus(slug: string, now: Date = new Date()): ProjectStatus {
  return withReadSnapshot(() => projectStatusRead(slug, now)); // lists findings and decisions twice: one stat per file (T20261126-25)
}

function projectStatusRead(slug: string, now: Date): ProjectStatus {
  const { data, body } = cardOf(slug);
  const { tasks } = listTasksWithWarnings({ project: slug });
  const counts: Record<string, number> = {};
  for (const t of tasks) counts[t.data.state] = (counts[t.data.state] ?? 0) + 1;
  const { findings } = listFindingsWithWarnings({ project: slug, state: [...UNRESOLVED] });
  const decisions = listDecisions({ project: slug });

  const raw = getSection(body, SUMMARY);
  const asOf = raw ? AS_OF.exec(raw.split("\n")[0])?.[1] ?? null : null;
  const text = raw ? (asOf ? raw.split("\n").slice(1).join("\n").trim() : raw) : null;
  const cutoff = asOf ? Date.parse(asOf) : NaN;
  const newer: string[] = [];
  const allFindings = listFindingsWithWarnings({ project: slug }).findings;
  if (Number.isFinite(cutoff)) {
    // `task digested` keeps `updated` (the done time), so a digested task done after the summary is still listed
    for (const t of tasks) if (Date.parse(t.data.updated) > cutoff) newer.push(t.data.id);
    for (const f of allFindings) if (Date.parse(f.data.updated) > cutoff) newer.push(f.data.id);
    // shortcut: decisions carry a date only, so one added later the same day as the summary is not seen; /digest writes the summary after the decisions
    for (const d of listDecisions({ project: slug, all: true })) if (d.date > asOf!.slice(0, 10)) newer.push(d.id);
  }
  // `newer` still lists every newer record; only the verdict has a threshold. No timestamp: cannot vouch for it
  const old = Number.isFinite(cutoff) && now.getTime() - cutoff > STALE_AFTER_HOURS * 3600_000;
  const state = !raw ? "yok" : !Number.isFinite(cutoff) || (old && newer.length > STALE_MIN_NEWER) ? "bayat" : "güncel";
  // derived from the records (the card's field is only a scan-time commit date and goes stale); the card value is the fallback when there are none
  const stamps = [...tasks.map((t) => t.data.updated), ...allFindings.map((f) => f.data.updated)].filter((s) => Number.isFinite(Date.parse(s)));
  const lastActivity = stamps.length ? stamps.reduce((a, b) => (Date.parse(b) > Date.parse(a) ? b : a)) : data.last_activity;

  const done = tasks.filter((t) => t.data.state === "done").sort((a, b) => b.data.updated.localeCompare(a.data.updated))[0];
  return {
    slug, status: data.status, last_activity: lastActivity, gate: data.gate ?? null,
    summary: { state, as_of: asOf, newer: newer.slice(0, 20), text, chars: text?.length ?? 0 },
    tasks: {
      counts,
      active: tasks.filter((t) => !CLOSED.includes(t.data.state)).map((t) => ({
        id: t.data.id, state: t.data.state, kind: t.data.kind, phase: t.data.phase ?? null, title: t.data.title, updated: t.data.updated,
      })),
      last_done: done ? { id: done.data.id, title: done.data.title, updated: done.data.updated } : null,
    },
    findings: {
      counts: Object.fromEntries(SEVERITIES.map((s) => [s, findings.filter((f) => f.data.severity === s).length]).filter(([, n]) => n)),
      open: findings
        .filter((f) => LISTED_SEVERITIES.includes(f.data.severity))
        .sort((a, b) => SEVERITIES.indexOf(a.data.severity) - SEVERITIES.indexOf(b.data.severity) || b.data.id.localeCompare(a.data.id))
        .slice(0, LIST_MAX)
        .map((f) => ({ id: f.data.id, severity: f.data.severity, state: f.data.state, title: f.data.title })),
    },
    ideas: { open: countOpenIdeas(slug) },
    decisions: {
      total: decisions.length,
      recent: [...decisions].sort((a, b) => b.date.localeCompare(a.date) || b.id.localeCompare(a.id)).slice(0, LIST_MAX).map((d) => ({ id: d.id, date: d.date, title: d.title, ...(d.until ? { until: d.until } : {}), ...(isDecisionExpired(d) ? { expired: true as const } : {}) })),
      expired: decisions.filter((d) => isDecisionExpired(d)).map((d) => d.id),
    },
  };
}
