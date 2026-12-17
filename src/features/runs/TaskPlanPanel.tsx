import { Check, GitPullRequest, X } from "lucide-react";
import { useState } from "react";
import type { TaskPlan } from "./model";

export function TaskPlanPanel({ accounts = [], busy, onApprove, onReject, plan }: { accounts?: { id: string; displayName: string }[]; busy: boolean; onApprove: (fullAccess: boolean, accounts?: (string | null)[]) => void; onReject: () => void; plan: TaskPlan }) {
  const [selected, setSelected] = useState<Record<string, string>>({});
  const [fullAccess, setFullAccess] = useState(false);
  return <section aria-label="Plan ready for approval" className="border-y border-line bg-surface px-4 py-4">
    <div className="flex items-start gap-3"><GitPullRequest aria-hidden="true" className="mt-0.5 shrink-0 text-waiting" size={16} /><div className="min-w-0 flex-1"><h2 className="text-sm font-medium text-primary">Plan ready for approval</h2><p className="mt-1 text-xs leading-5 text-secondary">{plan.summary || `${plan.assignments.length} assignments are ready to start.`}</p></div><span className="status-pill shrink-0">{plan.assignments.length} assignments</span></div>
    <ol className="mt-3 divide-y divide-line border-y border-line">{plan.assignments.map((assignment) => <li className="py-2.5" key={assignment.id}><div className="flex items-center gap-2"><strong className="text-xs font-medium text-primary">{assignment.title}</strong><span className="font-mono text-[11px] uppercase text-tertiary">{assignment.role}</span>
      {accounts.length > 0 && <select className="ml-auto max-w-44 rounded border border-line bg-panel px-2 py-1 text-xs text-secondary" disabled={busy} aria-label={"Account for " + assignment.title} value={selected[assignment.id] ?? ""} onChange={(event) => setSelected({ ...selected, [assignment.id]: event.target.value })}>
        <option value="">Automatic</option>
        {accounts.map((p) => <option key={p.id} value={p.id}>{p.displayName}</option>)}
      </select>}</div><p className="mt-1 text-xs leading-4 text-secondary">{assignment.instruction}</p>{assignment.dependsOn.length > 0 && <p className="mt-1 text-[10px] text-waiting">Starts after {assignment.dependsOn.join(", ")}</p>}{assignment.allowedPaths.length > 0 && <p className="mt-1 truncate font-mono text-[11px] text-tertiary">{assignment.allowedPaths.join(" · ")}</p>}</li>)}</ol>
    <label className={`mt-3 flex cursor-pointer items-start gap-2 rounded-md border p-2.5 ${fullAccess ? "border-failed/50 bg-[#211719]" : "border-line bg-chrome"}`}><input checked={fullAccess} className="mt-0.5 accent-failed" disabled={busy} onChange={(event) => setFullAccess(event.target.checked)} type="checkbox" /><span><strong className="block text-xs font-medium text-primary">Run agents with full permissions</strong><span className="mt-0.5 block text-[11px] leading-4 text-tertiary">Skips CLI approval prompts and sandboxing. Agents can access your computer outside their worktrees.</span></span></label>
    <div className="mt-3 flex gap-2"><button className="button-primary" disabled={busy} onClick={() => onApprove(fullAccess, Object.values(selected).some(Boolean) ? plan.assignments.map((item) => selected[item.id] || null) : undefined)} type="button"><Check aria-hidden="true" size={13} />{busy ? "Starting…" : "Approve and start"}</button><button className="button-secondary" disabled={busy} onClick={onReject} type="button"><X aria-hidden="true" size={13} />Reject plan</button></div>
  </section>;
}
