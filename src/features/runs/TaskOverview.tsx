import { Square, Check, Circle, CircleX, LoaderCircle, TerminalSquare } from "lucide-react";
import type { Task } from "../tasks";
import { ContextSharePanel } from "../context/ContextSharePanel";
import type { Run, TaskPlan } from "./model";
import { TaskPlanPanel } from "./TaskPlanPanel";

export function TaskOverview({ onStop, accounts, onApprovePlan, onRejectPlan, onSelectRun, plan, planBusy = false, runs, task }: { onStop?: (id: string) => void; accounts?: { id: string; displayName: string }[]; onApprovePlan?: (fullAccess: boolean, accounts?: (string | null)[]) => void; onRejectPlan?: () => void; onSelectRun: (id: string) => void; plan?: TaskPlan; planBusy?: boolean; runs: Run[]; task: Task }) {
  const active = runs.find((run) => run.status === "running")
    ?? runs.find((run) => run.status === "preparing")
    ?? [...runs].reverse().find((run) => ["failed", "cancelled", "waiting"].includes(run.status))
    ?? runs.find((run) => run.status === "queued") ?? runs.at(-1);
  const workers = runs.filter((run) => run.role !== "planner");
  const planning = !workers.length && runs.some((run) => run.role === "planner");
  const failed = active && ["failed", "cancelled"].includes(active.status);
  const succeeded = workers.length > 0 && workers.every((run) => run.status === "succeeded");
  const steps = [
    { label: "Plan", state: workers.length ? "complete" : failed ? "failed" : plan?.status === "proposed" ? "approval" : "active" },
    { label: "Build in isolated worktrees", state: planning ? "pending" : failed ? "failed" : succeeded ? "complete" : "active" },
    { label: "Review combined changes", state: succeeded ? "ready" : "pending" },
    { label: "Verify acceptance criteria", state: "pending" },
  ];
  return <div className="grid min-h-0 flex-1 overflow-auto bg-surface 2xl:grid-cols-[minmax(0,1fr)_18rem]" aria-label="Task overview">
    <div className="p-6">
      {plan && onApprovePlan && onRejectPlan && <TaskPlanPanel key={plan.id} accounts={accounts} busy={planBusy} onApprove={onApprovePlan} onReject={onRejectPlan} plan={plan} />}
      {!plan && active && <section>
        <p className="flex items-center gap-2 text-xs text-secondary"><span className={"size-2 rounded-full " + statusDot(active.status)} />{agentLabel(active, runs.indexOf(active))} · {active.background ? "Running in background" : active.status}</p>
        <h2 className="mt-3 text-xl font-semibold tracking-tight text-primary">{failed ? "Run needs attention" : planning ? "Planning your change" : active.title || task.title}</h2>
        <p className="mt-2 max-w-3xl whitespace-pre-wrap text-sm leading-6 text-secondary">{active.waitingReason || (planning ? task.description : active.instruction)}</p>
        {active.background && <p className="mt-2 text-xs text-tertiary">You can switch projects while this runs.{planning && " Review the plan here before work begins."}</p>}
        <div className="mt-4 flex gap-2">
          <button className="button-secondary" onClick={() => onSelectRun(active.id)} type="button" data-tip="Inspect agent output and worktree changes"><TerminalSquare size={14} />{active.background || active.status !== "running" ? "View run log" : "Open live terminal"}</button>
          {active.background && onStop && <button type="button" className="button-secondary" data-tip="Stop this run and keep its worktree" onClick={() => onStop(active.id)}><Square size={12} />Stop</button>}
        </div>
      </section>}
      <section className="mt-8">
        <h3 className="text-sm font-medium text-primary">Progress</h3>
        <ol aria-label="Task progress" className="mt-3 divide-y divide-line border-y border-line">{steps.map((step) => <li className="flex min-h-10 items-center gap-3 py-2 text-sm" key={step.label}>{step.state === "complete" ? <Check aria-hidden="true" className="text-complete" size={14} /> : step.state === "active" ? <LoaderCircle aria-hidden="true" className="text-accent" size={14} /> : step.state === "failed" ? <CircleX aria-hidden="true" className="text-failed" size={14} /> : <Circle aria-hidden="true" className="text-tertiary" size={14} />}<span className={step.state === "pending" ? "text-tertiary" : "text-primary"}>{step.label}</span><span className="ml-auto text-[10px] uppercase text-tertiary">{step.state}</span></li>)}</ol>
      </section>
      <ContextSharePanel runs={runs} />

      <section className="mt-8">
        <h3 className="text-sm font-medium text-primary">Agent activity</h3>
        {runs.length ? <ul className="mt-3 divide-y divide-line border-y border-line">{runs.map((run, index) => <li className="flex min-h-14 items-center gap-3 py-2" key={run.id}><span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${statusDot(run.status)}`} /><span className="min-w-0 flex-1"><strong className="block truncate text-sm font-medium">{agentLabel(run, index)}</strong><span className="block truncate text-xs text-tertiary">{run.instruction}</span></span><span className="status-pill">{run.status}</span></li>)}</ul> : <p className="mt-2 text-sm text-tertiary">No agent activity yet.</p>}
      </section>

      <section className="mt-8">
        <h3 className="text-sm font-medium text-primary">Acceptance criteria</h3>
        {task.acceptanceCriteria.length ? <ul className="mt-3 divide-y divide-line border-y border-line">{task.acceptanceCriteria.map((criterion) => <li className="flex min-h-10 items-start gap-3 py-2 text-sm text-secondary" key={criterion}><Circle aria-hidden="true" className="mt-0.5 shrink-0 text-tertiary" size={14} /><span>{criterion}</span></li>)}</ul> : <p className="mt-2 text-sm text-tertiary">No acceptance criteria were supplied for this quick task.</p>}
      </section>
    </div>

    <aside className="hidden bg-chrome p-4 2xl:block" aria-label="Assigned agents">
      <div className="flex items-center justify-between"><h3 className="text-xs font-semibold uppercase tracking-wider text-secondary">Agents</h3><span className="font-mono text-[10px] text-tertiary">{runs.length}</span></div>
      <div className="mt-3 grid gap-1">{runs.map((run, index) => <button className="flex min-h-14 w-full items-center gap-3 rounded-md px-2 text-left hover:bg-panel" key={run.id} onClick={() => onSelectRun(run.id)} type="button"><span aria-hidden="true" className={`size-2 shrink-0 rounded-full ${statusDot(run.status)}`} /><span className="min-w-0 flex-1"><strong className="block truncate text-xs font-medium">{run.role === "planner" ? "Planner" : run.title || (index === 0 ? "Lead" : `Agent ${index + 1}`)}</strong><span className="block truncate text-[11px] text-tertiary">{run.providerName}</span></span><span className="text-[10px] uppercase text-secondary">{run.status}</span></button>)}</div>
    </aside>
  </div>;
}

export function agentLabel(run: Run, index: number) {
  const role = run.role === "planner" ? "Planner" : run.title || (index === 0 ? "Lead" : `Agent ${index + 1}`);
  return `${role} · ${run.providerName}`;
}

export function statusDot(status: string) {
  if (["queued", "preparing", "running", "working"].includes(status)) return "bg-accent";
  if (status === "waiting") return "bg-waiting";
  if (status === "succeeded") return "bg-complete";
  if (["failed", "cancelled"].includes(status)) return "bg-failed";
  return "bg-tertiary";
}
