/** Pending multi-machine gates (K6): final-gate tasks whose card lists ≥2 machines but lack a "Gate <makine>: yeşil|ATLANDI" line. */
export interface GateWaitTask { id: string; project: string; parent: string | null; state: string; kind: string; body: string }

const esc = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
// anchored at the line start like task close's evidence check: free text mentioning the pattern is not evidence
const hasLine = (body: string, m: string): boolean => new RegExp(`^- \\S+ Gate ${esc(m)}: (yeşil [0-9a-f]{7,40}|ATLANDI)\\b`, "m").test(body);

/**
 * Per missing machine, the ids of awaiting_approval final-gate tasks (pipeline roots / standalone) without its gate line.
 * `self` is the brain machine: `task close` runs its gate itself, so it is never "waiting". No network: pure text check.
 */
export function gateWaiting(
  tasks: GateWaitTask[],
  machinesOf: (project: string) => string[],
  self: string | null,
): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const t of tasks) {
    if (t.state !== "awaiting_approval" || t.parent) continue;
    const ms = machinesOf(t.project);
    if (ms.length < 2) continue;
    for (const m of ms) if (m !== self && !hasLine(t.body, m)) (out[m] ??= []).push(t.id);
  }
  return out;
}

export function gateWaitingText(w: Record<string, string[]>): string {
  return Object.keys(w).sort().map((m) => `${w[m].length} görev ${m} gate'i bekliyor`).join(", ");
}
