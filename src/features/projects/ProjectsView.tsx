import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowUpRight, File, FolderOpen, GitBranch, Play, ImagePlus, ListChecks, Cable, X, FolderGit2, GitPullRequest, Layers, ShieldCheck } from "lucide-react";
import { getProjectStatus, listProjectFiles, listProjects, openProject } from "./api";
import { listProviders, type GenericProfile } from "../providers";
import { listServers, type McpServer } from "../tools";
import { GoalTemplates, type Starter } from "./GoalTemplates";
import { emptyGoal, useGoalDrafts } from "./drafts";
import { Dictation } from "./Dictation";
import { draftSpecification } from "./intent";
import type { GoalSpec, Project } from "./model";

type Props = {
  onManageTools?: () => void;
  drafts?: ReturnType<typeof useGoalDrafts>;
  selectedProject?: Project | null;
  onSelect?: (project: Project) => void;
  onStartGoal?: (project: Project, goal: string, confirmDirtyBase: boolean, spec?: GoalSpec) => Promise<void>;
};

export function ProjectsView({ onManageTools, drafts, selectedProject, onSelect, onStartGoal }: Props) {
  const [projects, setProjects] = useState<Project[]>([]);
  const [selected, setSelected] = useState<Project | null>(selectedProject ?? null);
  const [files, setFiles] = useState<string[]>([]);
  const [fileTotal, setFileTotal] = useState(0);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [filesLoading, setFilesLoading] = useState(false);
  const [accounts, setAccounts] = useState<GenericProfile[]>([]);
  const [toolsOpen, setToolsOpen] = useState(false);
  const [library, setLibrary] = useState<McpServer[]>([]);
  useEffect(() => { listServers().then(setLibrary).catch(() => undefined); }, []);
  const localDrafts = useGoalDrafts();
  const [values, setValues] = drafts ?? localDrafts;
  const key = selected?.id ?? "";
  const { goal, fields, expanded, images, providerId, servers: chosen } = values[key] ?? emptyGoal();
  const servers = (chosen ?? library.filter((item) => item.defaultOn).map((item) => item.id)).filter((id) => library.some((item) => item.id === id));
  function change(patch: Partial<ReturnType<typeof emptyGoal>>) {
    setValues((old) => ({ ...old, [key]: { ...(old[key] ?? emptyGoal()), ...patch } }));
  }
  function applyTemplate(starter: Starter) {
    change({
      goal: goal.trim() ? goal : starter.title,
      expanded: true,
      fields: {
        ...fields,
        requirements: fields.requirements || starter.requirements,
        criteria: fields.criteria || starter.criteria,
        scenarios: fields.scenarios || starter.scenarios,
      },
    });
    const input = document.getElementById("project-goal") as HTMLTextAreaElement | null;
    input?.focus();
    input?.scrollIntoView?.({ block: "center" });
  }
  const planner = accounts.find((p) => p.id === providerId) ?? accounts[0];
  const toolSupport = planner?.providerType === "codex" || planner?.providerType === "claude";
  useEffect(() => {
    listProviders().then((items) => setAccounts(items.filter((p) => p.status === "active"))).catch(() => undefined);
  }, []);
  useEffect(() => { setToolsOpen(false); }, [key]);
  function toggleSpecification() {
    if (!expanded && goal.includes("\n") && !Object.values(fields).some(Boolean)) {
      change({ ...draftSpecification(goal), expanded: true });
    } else change({ expanded: !expanded });
  }
  async function attach() {
    try {
      const files = await open({ multiple: true, filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }] });
      if (files) change({ images: [...new Set([...images, ...files])].slice(0, 4) });
    } catch (reason) { setError(message(reason)); }
  }
  const [starting, setStarting] = useState(false);

  useEffect(() => {
    listProjects()
      .then((items) => { setProjects(items); setSelected((current) => current ?? selectedProject ?? items[0] ?? null); })
      .catch((reason) => setError(message(reason)))
      .finally(() => setLoading(false));
  }, []);
  useEffect(() => { if (selectedProject) setSelected(selectedProject); }, [selectedProject?.id]);
  useEffect(() => {
    if (!selected) return;
    let cancelled = false;
    const refresh = () => getProjectStatus(selected.path).then((git) => {
      if (cancelled || sameStatus(git, selected.git)) return;
      const updated = { ...selected, git };
      setSelected(updated);
      onSelect?.(updated);
    }).catch(() => undefined);
    const timer = window.setInterval(() => { if (!document.hidden) void refresh(); }, 5000);
    return () => { cancelled = true; window.clearInterval(timer); };
  }, [selected?.id, selected?.path, selected?.git.isRepository, selected?.git.branch, selected?.git.revision, selected?.git.dirty]);
  useEffect(() => {
    let cancelled = false;
    if (!selected?.git.isRepository) { setFiles([]); setFileTotal(0); return; }
    setFilesLoading(true);
    listProjectFiles(selected.id).then((result) => { if (!cancelled) { setFiles(result.items); setFileTotal(result.total); } }).catch((reason) => !cancelled && setError(message(reason))).finally(() => !cancelled && setFilesLoading(false));
    return () => { cancelled = true; };
  }, [selected?.id, selected?.git.isRepository]);

  function select(project: Project) { setSelected(project); onSelect?.(project); }
  async function startGoal(event: React.FormEvent) {
    event.preventDefault();
    if (!selected || !onStartGoal || starting || !goal.trim()) return;
    setError(""); setStarting(true);
    try {
      const lines = (text: string) => [...new Set(text.split("\n").map((line) => line.trim()).filter(Boolean))];
      const description = [goal.trim(), fields.requirements.trim() && "Functional requirements\n" + fields.requirements.trim(),
        fields.behavior.trim() && "Expected behavior\n" + fields.behavior.trim(),
        fields.scenarios.trim() && "Test scenarios\n" + fields.scenarios.trim()].filter(Boolean).join("\n\n");
      if (!planner && !Object.values(fields).some(Boolean)) await onStartGoal(selected, description, selected.git.dirty);
      else await onStartGoal(selected, description, selected.git.dirty, {
        criteria: lines(fields.criteria), constraints: lines(fields.constraints), commands: lines(fields.commands),
        planner: planner && { providerId: planner.id, servers: toolSupport ? servers : [], images: toolSupport ? images : [] },
      });
      change(emptyGoal());
    }
    catch (reason) { setError(message(reason)); }
    finally { setStarting(false); }
  }
  async function chooseProject() {
    const path = await open({ directory: true, multiple: false, title: "Open project" });
    if (!path) return;
    setError("");
    try {
      const project = await openProject(path);
      setProjects((current) => [project, ...current.filter((item) => item.id !== project.id)]);
      select(project);
    } catch (reason) { setError(message(reason)); }
  }

  return <div className="project-page">
    {error && <p className="error-banner" role="alert">{error}</p>}
    {loading ? <p className="empty-row" role="status">Loading projects…</p> : !selected ? <section className="welcome">
      <div className="welcome-mark"><FolderGit2 size={28} strokeWidth={1.6} /></div>
      <h1>Open your first project</h1>
      <p>Choose a local Git repository to plan a change and verify it before merging.</p>
      <button className="button-primary" onClick={chooseProject} type="button"><FolderOpen size={15} />Choose folder</button>
      <ol className="steps">
        <li><Layers />Plan<span>Review the scope and acceptance criteria.</span></li>
        <li><GitBranch />Build<span>Run agents in isolated worktrees.</span></li>
        <li><ShieldCheck />Verify<span>Check the combined changes and inspect failures.</span></li>
        <li><GitPullRequest />Merge<span>Approve the exact diff and merge locally.</span></li>
      </ol>
    </section> : <>
      <header className="flex items-center gap-3 border-b border-line pb-5">
        <FolderGit2 size={20} className="shrink-0 text-accent" />
        <div className="min-w-0 flex-1"><h1 className="truncate text-lg font-semibold">{selected.name}</h1><p className="truncate text-xs text-tertiary">{selected.path}</p></div>
        <button className="button-secondary" onClick={chooseProject} type="button"><FolderOpen size={14} />Open project</button>
      </header>
      <section className="composer">
        <h2>What should we build?</h2>
        <p className="mb-5 mt-2 text-[13px] text-secondary">Describe a change. Review the plan, then follow the work through verification.</p>
        {selected.git.isRepository && selected.git.revision && onStartGoal ? <form className="goal-editor" onSubmit={startGoal}>
          <label className="sr-only" htmlFor="project-goal">What do you want the agent to do?</label>
          <textarea autoFocus className="project-goal min-h-24 w-full resize-y bg-transparent px-4 py-3 text-sm leading-6 outline-none placeholder:text-tertiary" id="project-goal" onChange={(e) => change({ goal: e.target.value })} onKeyDown={(e) => {
            if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !e.nativeEvent.isComposing) {
              e.preventDefault();
              e.currentTarget.form?.requestSubmit();
            }
          }} placeholder="Describe a feature, paste a brief, or explain a bug…" required value={goal} />
          {expanded && <section className="spec-editor" aria-label="Engineering specification">
            <div className="flex items-center justify-between"><h3 className="text-sm font-medium">How will we know it works?</h3><button type="button" onClick={toggleSpecification} aria-label="Collapse specification" data-tip="Keep your edits and collapse"><X size={15} /></button></div>
            <div className="spec-grid">
              <label>Acceptance criteria<textarea rows={3} placeholder="One observable result per line" value={fields.criteria} onChange={(e) => change({ fields: { ...fields, criteria: e.target.value } })} /></label>
              <label>Verification commands<textarea rows={3} placeholder="One trusted command per line" value={fields.commands} onChange={(e) => change({ fields: { ...fields, commands: e.target.value } })} /></label>
            </div>
            <p className="text-xs leading-5 text-tertiary">Commands run locally during verification and merge. Leave blank to skip command checks.</p>
            <details open={Boolean(fields.requirements || fields.constraints || fields.behavior || fields.scenarios)}>
              <summary>Requirements, constraints and test scenarios</summary>
              <div className="spec-grid">{([["requirements","Functional requirements","What must be possible?"],["behavior","Expected behavior","How should it respond?"],["constraints","Technical constraints","What must stay the same?"],["scenarios","Test scenarios","Which edge cases should QA try?"]] as const).map(([name,label,hint]) =>
                <label key={name}>{label}<textarea rows={2} placeholder={hint} value={fields[name]} onChange={(e) => change({ fields: { ...fields, [name]: e.target.value } })} /></label>)}</div>
            </details>
          </section>}
          {images.map((image) => <button key={image} type="button" className="button-secondary mb-2 ml-3" data-tip="Remove reference image" onClick={() => change({ images: images.filter((i) => i !== image) })}>{image.split(/[\\/]/).pop()}<X size={12} /></button>)}
          {toolsOpen && <fieldset className="tools-picker">
            <legend className="sr-only">Planner tools</legend>
            <div className="mb-3 flex items-center justify-between">
              <strong className="font-medium text-primary">Tools for this goal · {servers.length}/8</strong>
              {onManageTools && <button type="button" className="inline-flex items-center gap-1 text-accent" onClick={onManageTools} data-tip="Open your MCP library and keep this draft">Manage tools <ArrowUpRight size={13} /></button>}
            </div>
            {toolSupport && library.map((entry) =>
              <label key={entry.id} data-tip={entry.lastCheck?.message ?? "Not tested yet"}>
                <input type="checkbox" checked={servers.includes(entry.id)} disabled={servers.length >= 8 && !servers.includes(entry.id)} onChange={(e) => change({ servers: e.target.checked ? [...servers,entry.id] : servers.filter((s) => s !== entry.id) })} />{entry.name}{entry.lastCheck?.status === "failed" && <span className="text-failed">Not working</span>}
              </label>)}
            <p className="mt-2 text-tertiary">{!toolSupport ? "Choose a connected Claude Code or Codex account to use MCP." : !library.length ? "No servers installed yet. Open Manage tools to add one." : "Selected services can receive project data. Approve access in the CLI."}</p>
          </fieldset>}
          {selected.git.dirty && <p className="mx-4 mb-3 text-xs text-waiting">Runs use committed HEAD. Local edits stay here.</p>}
          <div className="goal-actions">
            {accounts.length > 0 ? <select aria-label="Planner account" value={planner?.id} onChange={(e) => {change({ providerId: e.target.value, images: [], servers: null }); setToolsOpen(false);}}>{accounts.map((p) => <option key={p.id} value={p.id}>{p.displayName}</option>)}</select> : <span className="text-xs text-tertiary">Automatic CLI</span>}
            <Dictation key={selected.id} onText={(text) => change({ goal: [goal, text].filter(Boolean).join(" ") })} onError={setError} />
            <button type="button" data-tip="Review requirements, acceptance criteria and test commands" aria-expanded={expanded} onClick={toggleSpecification}><ListChecks size={15} />Specification{Object.values(fields).some(Boolean) && <span className="size-1.5 rounded-full bg-accent" />}</button>
            {toolSupport && <button type="button" disabled={images.length >= 4} onClick={attach} title="Attach a screenshot or sketch" aria-label="Attach image"><ImagePlus size={15} /></button>}
              <button type="button" data-tip="Choose MCP servers for this goal" aria-expanded={toolsOpen} onClick={() => setToolsOpen(!toolsOpen)}><Cable size={15} />Tools {servers.length || ""}</button>
            <button type="submit" data-tip={goal.trim() ? "Start planning · Ctrl Enter" : "Enter a goal to begin"} disabled={starting || !goal.trim()} className="button-primary ml-auto"><Play size={13} />{starting ? "Preparing…" : "Start agent"}</button>
          </div>
        </form> : <p className="warning-banner">{selected.git.isRepository ? "This repository has no commits yet. Create its first commit so SubShell has a safe worktree base." : "Git is required to create isolated agent worktrees in this project."}</p>}
      </section>
      {selected.git.isRepository && selected.git.revision && onStartGoal && <GoalTemplates onPick={applyTemplate} />}
      <div className="mt-8 grid gap-8 lg:grid-cols-[minmax(0,1fr)_17rem]">
        <section><div className="flex items-center justify-between border-b border-line px-2 py-2"><h3 className="table-label">Project files</h3><span className="font-mono text-[10px] text-tertiary">{fileTotal}</span></div>{filesLoading ? <p className="empty-row">Reading project files…</p> : files.length ? <ul className="max-h-72 overflow-auto py-1" role="list">{files.map((path) => <li className="flex min-h-8 items-center gap-2 rounded px-2 font-mono text-[11px] text-secondary hover:bg-panel" key={path}><File aria-hidden="true" className="shrink-0 text-tertiary" size={13} /><span className="truncate">{path}</span></li>)}</ul> : <p className="empty-row">No project files found.</p>}</section>
        <section><h3 className="table-label border-b border-line px-2 py-2">Recent projects</h3>{projects.filter((project) => project.id !== selected.id).length ? projects.filter((project) => project.id !== selected.id).map((project) => <button className="flex min-h-11 w-full items-center gap-2 rounded px-2 text-left text-xs hover:bg-panel" key={project.id} onClick={() => select(project)} type="button"><FolderOpen className="shrink-0 text-tertiary" size={13} /><span className="min-w-0 flex-1 truncate font-medium text-primary">{project.name}</span><span className="font-mono text-[9px] text-tertiary">{project.git.branch ?? "detached"}</span></button>) : <p className="px-2 py-3 text-xs leading-5 text-tertiary">Other folders you open will appear here.</p>}</section>
      </div>
    </>}
  </div>;
}

function message(error: unknown) {
  const detail = typeof error === "string" ? error : error && typeof error === "object" && "message" in error ? String(error.message) : "";
  if (detail.includes("reading 'invoke'")) return "SubShell's desktop backend is unavailable. Restart the desktop app, then try again.";
  return detail || "The project folder could not be read. Check that the folder still exists, then try again.";
}
function sameStatus(left: Project["git"], right: Project["git"]) { return left.isRepository === right.isRepository && left.branch === right.branch && left.revision === right.revision && left.dirty === right.dirty; }
