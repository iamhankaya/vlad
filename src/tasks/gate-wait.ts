/** Pending multi-machine gates (K6): pipeline roots at the final gate whose card lists ≥2 machines but lack a gate evidence line for the commit to be gated. */
export interface GateWaitTask { id: string; project: string; parent: string | null; state: string; kind: string; body: string }

export interface GateWaitDeps {
  machinesOf: (project: string) => string[];
  /** The machine `task close` runs the gate on itself (pin ?? self); null when unknown: the task is then not reported (no guessing). */
  ranOn: (t: GateWaitTask) => string | null;
  /** Local head of the branch to be gated; null when it cannot be read (remote-pinned): any sha then counts. */
  headOf: (t: GateWaitTask) => string | null;
}

const esc = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

/**
 * Evidence is `Gate <m>: yeşil <sha>` or an approved `Gate <m>: ATLANDI @ <sha>`, anchored at the line start like `task close`
 * and bound to the gated commit (sha ≥7 hex prefix of the head) when the head is known: an older green/skip line does not close the wait.
 */
function hasEvidence(body: string, m: string, head: string | null): boolean {
  const re = new RegExp(`^- \\S+ Gate ${esc(m)}: (?:yeşil|ATLANDI @) ([0-9a-f]{7,40})\\b`, "gm");
  return [...body.matchAll(re)].some((x) => !head || head.startsWith(x[1]));
}

/**
 * Per missing machine, the ids of the tasks `task close` would stop on: awaiting_approval pipeline roots (kind=pipeline, no parent;
 * single tasks and research are only warned about / skipped by close) of a card with ≥2 machines. No network: pure text check.
 */
export function gateWaiting(tasks: GateWaitTask[], d: GateWaitDeps): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const t of tasks) {
    if (t.state !== "awaiting_approval" || t.parent || t.kind !== "pipeline") continue;
    const ms = d.machinesOf(t.project);
    if (ms.length < 2) continue;
    const ran = d.ranOn(t);
    if (!ran) continue;
    const head = d.headOf(t);
    for (const m of ms) if (m !== ran && !hasEvidence(t.body, m, head)) (out[m] ??= []).push(t.id);
  }
  return out;
}

export function gateWaitingText(w: Record<string, string[]>): string {
  return Object.keys(w).sort().map((m) => `${w[m].length} görev ${m} gate'i bekliyor`).join(", ");
}
