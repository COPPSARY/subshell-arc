import { useEffect, useState } from "react";
import { AlertTriangle, Check, GitMerge, ListPlus, RotateCcw } from "lucide-react";
import { PreviewPanel } from "../preview";
import { enqueueMerge } from "../workspace";
import { verifyReview, repairReview, deployPreview, approveReview, getReview, mergeReview, sendBackReview } from "./api";
import type { Review } from "./model";

export function ReviewView({ taskId, readOnly = false }: { taskId: string; readOnly?: boolean }) {
  const [review, setReview] = useState<Review | null>(null);
  const [deployment, setDeployment] = useState("");
  const [autoRepair, setAutoRepair] = useState(false);
  const [progress, setProgress] = useState("");
  const [feedback, setFeedback] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [mergedRevision, setMergedRevision] = useState("");
  const [queued, setQueued] = useState(false);
  const [materializedPatch, setMaterializedPatch] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setReview(null); setDeployment(""); setMergedRevision(""); setFeedback(""); setError(""); setQueued(false);
    setMaterializedPatch(null);
    getReview(taskId).then((value) => active && setReview(value)).catch((reason) => active && setError(errorMessage(reason)));
    return () => { active = false; };
  }, [taskId]);

  async function act(action: () => Promise<Review>) {
    setBusy(true); setError("");
    try { const next = await action(); if (next.id !== review?.id) setMaterializedPatch(null); setReview(next); } catch (reason) { setError(errorMessage(reason)); } finally { setBusy(false); }
  }

  async function merge() {
    if (!review) return;
    setBusy(true); setError("");
    try { setMergedRevision(await mergeReview(review.id, review.fingerprint)); } catch (reason) { setError(errorMessage(reason)); }
    finally { await getReview(taskId).then(setReview).catch(() => undefined); setBusy(false); }
  }
  async function queueMerge() {
    if (!review) return;
    setBusy(true); setError("");
    try { await enqueueMerge(review.id, review.fingerprint); setQueued(true); } catch (reason) { setError(errorMessage(reason)); } finally { setBusy(false); }
  }

  if (error && !review) return <p className="error-banner" role="alert">{error}</p>;
  if (!review) return <p className="empty-row">Assembling the exact combined review…</p>;
  const commands = review.validationCommands ?? [];
  const history = review.reports ?? [];
  const latest = history.find((item) => item.attemptId === review.id);
  const passed = !!latest?.checks.length && latest.checks.every((check) => check.status === "passed");
  const failure = latest?.checks.find((check) => check.status === "failed");
  const writers = review.runs.filter((run) => run.files.length);
  const owners = writers.length === 1 ? writers : writers.filter((run) => run.files.some((file) => failure?.output.replaceAll("\\", "/").includes(file)));
  const repairable = failure && owners.length === 1 && latest?.checks.every((item) => ["passed","failed"].includes(item.status));
  const merged = mergedRevision || review.mergedRevision;
  const pending = review.decision === "pending" && !readOnly;
  const canApprove = !commands.length || passed;
  async function check(repair: boolean) {
    if (!review) return;
    setProgress(repair ? "Repairing and rechecking…" : "Checking combined changes…");
    await act(async () => {
      if (repair) return repairReview(review.id, review.fingerprint);
      const checked = await verifyReview(review.id, review.fingerprint);
      const results = checked.reports?.[0]?.checks ?? [];
      if (autoRepair && !failure && results.some((c) => c.status === "failed") && results.every((c) => c.status === "failed" || c.status === "passed")) {
        setProgress("Routing failures and rechecking…");
        return repairReview(checked.id, checked.fingerprint);
      }
      return checked;
    });
    setProgress("");
  }
  async function deploy() {
    if (!review || !window.confirm("Upload the merged revision to the linked Vercel project as a preview? This shares code externally and may incur charges.")) return;
    setBusy(true); setError(""); setProgress("Deploying preview…");
    try { setDeployment(await deployPreview(review.id, review.fingerprint)); }
    catch (reason) { setError(errorMessage(reason)); }
    finally { setBusy(false); setProgress(""); }
  }
  return <div className="min-h-0 flex-1 overflow-auto bg-surface p-5">
    <header className="flex flex-wrap items-start gap-4 border-b border-line pb-4">
      <div className="min-w-0 flex-1"><p className="text-[11px] font-semibold uppercase tracking-wider text-tertiary">Combined review · attempt {review.attemptNumber}</p><h2 className="mt-1 text-xl font-medium">{review.runs.length} agent result{review.runs.length === 1 ? "" : "s"}</h2><p className="mt-1 font-mono text-[11px] text-tertiary">Base {review.baseRevision.slice(0, 8)} · {review.fingerprint.slice(0, 12)}</p></div>
      {pending && <button className="button-primary" disabled={busy || !canApprove} onClick={() => act(() => approveReview(review.id, review.fingerprint))} type="button"><Check size={14} />Approve exact result</button>}
      {review.decision === "approved" && readOnly && <span className="status-pill text-complete">Merged and archived</span>}
      {review.decision === "approved" && !readOnly && !merged && !queued && <><button className="button-secondary" disabled={busy} onClick={queueMerge} type="button"><ListPlus size={14} />Add to merge queue</button><button className="button-primary" disabled={busy} onClick={merge} type="button"><GitMerge size={14} />Merge locally</button></>}
      {queued && <span className="status-pill text-waiting">Queued for merge</span>}
      {mergedRevision && <span className="status-pill text-complete">Merged {mergedRevision.slice(0, 8)}</span>}
    </header>
    {error && <p className="error-banner mt-4" role="alert">{error}</p>}
    <section className="border-b border-line py-5 text-xs" aria-label="Independent verification">
      <div className="flex flex-wrap items-center gap-2">
        <h3 className="mr-auto text-sm font-medium">Independent verification</h3>
        {pending && commands.length > 0 && !failure && <label className="flex items-center gap-1.5 text-secondary">
          <input type="checkbox" disabled={busy} checked={autoRepair} onChange={(e) => setAutoRepair(e.target.checked)} />Auto-repair · 2 tries max
        </label>}
        {pending && commands.length > 0 && <button className="button-secondary" disabled={busy} onClick={() => check(false)} type="button">{latest ? "Run checks again" : "Run checks"}</button>}
        {pending && repairable && <button className="button-secondary" disabled={busy} onClick={() => check(true)} type="button">Repair with {owners[0].title} · 2 tries max</button>}
        {merged && latest?.phase === "merge" && passed && !deployment && <button className="button-secondary" disabled={busy} onClick={deploy} type="button">Deploy Vercel preview</button>}
      </div>
      {progress && <p className="mt-2 text-accent" role="status">{progress}</p>}
      {deployment && <p className="mt-2 select-all break-all text-complete">{deployment}</p>}
      {review.acceptanceCriteria?.length ? <div className="my-3"><h4 className="mb-1 text-secondary">Acceptance criteria · inspect coverage</h4>
        <ul className="list-disc space-y-1 pl-5">{review.acceptanceCriteria.map((item,index) => <li key={index}>{item}</li>)}</ul></div> : <p className="mt-2 text-tertiary">No acceptance criteria supplied.</p>}
      {!latest && (commands.length ? <ul>{commands.map((command,index) => <li key={index} className="mt-2 font-mono text-secondary">{command} · Not tested</li>)}</ul> : <p className="mt-2 text-waiting">Not tested · No verification commands configured. Approval is manual.</p>)}
      {commands.length > 0 && pending && <p className="mt-2 text-tertiary">Runs trusted shell commands locally. Auto-repair uses the assigned account and can incur charges. Only command results are graded.</p>}
      {failure && !repairable && <p className="mt-2 text-waiting">Resolve blocked checks or send feedback to the team. Automatic repair needs one clear owner.</p>}
      {history.map((report,index) => <details key={report.createdAt + index} className="mt-3 rounded-md border border-line px-3 py-2" open={report === latest}>
        <summary className="text-secondary">Attempt {report.attemptNumber} · {report.phase} · {new Date(report.createdAt).toLocaleString()}</summary>
        {report.checks.map((item,i) => <div key={i} className="mt-2 border-t border-line pt-2">
          <div className="flex items-baseline gap-3"><code className="min-w-0 flex-1 break-all">{item.command}</code>
          <span className={item.status === "passed" ? "text-complete" : item.status === "failed" ? "text-failed" : "text-waiting"}>{{ passed: "Passed", failed: "Failed", blocked: "Blocked", not_tested: "Not tested" }[item.status]}{item.exitCode != null && " · exit " + item.exitCode}</span></div>
          {item.output && <pre className="mt-2 max-h-40 overflow-auto whitespace-pre-wrap break-all bg-app p-2 text-[11px] text-secondary">{item.output}</pre>}
        </div>)}
        {report.feedback && <pre className="mt-3 whitespace-pre-wrap text-waiting">{report.feedback}</pre>}
      </details>)}
    </section>
    <PreviewPanel key={review.id} onCombinedPatch={setMaterializedPatch} review={review} />
    {review.conflicts.length > 0 && <section className="mt-5"><h3 className="flex items-center gap-2 text-sm font-medium"><AlertTriangle className="text-waiting" size={15} />Check these overlaps</h3><ul className="mt-2 divide-y divide-line border-y border-line">{review.conflicts.map((flag, index) => <li className="py-2 text-xs" key={`${flag.category}-${index}`}><strong className="mr-2 uppercase text-waiting">{flag.category.replaceAll("_", " ")}</strong><span className="text-secondary">{flag.evidence}</span></li>)}</ul></section>}
    <section className="mt-5 grid gap-3 xl:grid-cols-2">{review.runs.map((run) => <article className="rounded-md bg-panel p-3" key={run.runId}><div className="flex items-center justify-between gap-2"><h3 className="text-sm font-medium">{run.title}</h3><span className="text-[10px] text-tertiary">{run.providerName}</span></div><p className="mt-1 text-xs text-secondary">{run.explanation || run.instruction}</p><ul className="mt-3 font-mono text-[11px] text-tertiary">{run.files.map((file) => <li key={file}>{file}</li>)}</ul><p className="mt-3 text-[10px] text-tertiary">Context {run.contextManifest.totalBytes?.toLocaleString() ?? "unknown"} bytes · {(run.contextManifest.entries ?? []).filter((entry) => entry.included).length} sources</p></article>)}</section>
    {review.validationEvidence.length > 0 && <section className="mt-5"><h3 className="text-sm font-medium">Agent-reported results</h3><ul className="mt-2 divide-y divide-line border-y border-line">{review.validationEvidence.map((item, index) => <li className="py-2 text-xs text-secondary" key={`${item.runId}-${index}`}>{item.summary}</li>)}</ul></section>}
    <section className="mt-5"><h3 className="text-sm font-medium">{materializedPatch === null ? "Agent patches" : "Exact combined diff"}</h3><pre className="mt-2 max-h-[32rem] overflow-auto rounded-md bg-app p-4 font-mono text-[11px] leading-5 text-secondary">{(materializedPatch ?? review.combinedPatch) || "No file changes."}</pre></section>
    {pending && <section className="mt-5 border-t border-line pt-5"><div className="max-w-3xl"><h3 className="text-sm font-medium text-primary">Request changes</h3><p className="mt-1 text-xs leading-5 text-tertiary">Explain what the agents should revise before you approve this result.</p><label className="mt-4 block text-xs font-medium text-secondary" htmlFor="review-feedback">Feedback</label><textarea className="mt-2 min-h-24 w-full resize-y rounded-md border border-line-strong bg-app px-3 py-2 text-sm leading-5 text-primary focus-visible:outline-line-strong" id="review-feedback" onChange={(event) => setFeedback(event.target.value)} placeholder="Describe the required changes…" rows={4} value={feedback} /><div className="mt-3 flex justify-end"><button className="button-secondary" disabled={busy || !feedback.trim()} onClick={() => act(() => sendBackReview(review.id, review.fingerprint, feedback))} type="button"><RotateCcw size={14} />Send back</button></div></div></section>}
  </div>;
}

function errorMessage(error: unknown) {
  return error && typeof error === "object" && "message" in error ? String(error.message) : String(error);
}
