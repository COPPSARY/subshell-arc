import { useEffect, useState } from "react";
import { ChevronRight, Plus, RefreshCw, Search, Trash2 } from "lucide-react";
import { checkServer, listServers, removeServer, saveServer } from "./api";
import { catalog, fromCatalog, parseConfig, toSave, type CatalogEntry, type McpServer, type SaveServer } from "./model";
import { ServerIcon } from "./ServerIcon";

const categories = ["All", ...new Set(catalog.map((entry) => entry.category))];
const access = { none: "No account needed", oauth: "Sign-in required", token: "Access key required" };
type Tab = "installed" | "browse" | "custom";

export function ToolsView() {
  const [servers, setServers] = useState<McpServer[]>([]);
  const [loading, setLoading] = useState(true);
  const [tab, setTab] = useState<Tab>("browse");
  const [query, setQuery] = useState("");
  const [category, setCategory] = useState("All");
  const [openId, setOpenId] = useState("");
  const [setup, setSetup] = useState<CatalogEntry | null>(null);
  const [checking, setChecking] = useState<string[]>([]);
  const [error, setError] = useState("");

  useEffect(() => {
    listServers()
      .then((items) => { setServers(items); if (items.length) setTab("installed"); })
      .catch((reason) => setError(message(reason)))
      .finally(() => setLoading(false));
  }, []);

  function put(server: McpServer) {
    setServers((items) => [...items.filter((item) => item.id !== server.id), server].sort((left, right) => left.name.localeCompare(right.name)));
  }
  async function check(id: string) {
    setChecking((ids) => [...ids, id]);
    try { put(await checkServer(id)); }
    catch (reason) { setError(message(reason)); }
    finally { setChecking((ids) => ids.filter((item) => item !== id)); }
  }
  async function save(input: SaveServer, test = false) {
    setError("");
    try {
      const saved = await saveServer(input);
      put(saved);
      if (test) void check(saved.id);
      return true;
    } catch (reason) { setError(message(reason)); return false; }
  }
  async function install(entry: CatalogEntry, secrets: Record<string, string> = {}) {
    if (entry.secrets?.some((secret) => secret.required && !secrets[secret.name])) { setSetup(entry); return; }
    if (await save(fromCatalog(entry, secrets), true)) setSetup(null);
  }
  async function remove(server: McpServer) {
    if (!window.confirm(`Remove ${server.name} and its saved credentials?`)) return;
    setError("");
    try { await removeServer(server.id); setServers((items) => items.filter((item) => item.id !== server.id)); }
    catch (reason) { setError(message(reason)); }
  }

  const needle = query.trim().toLowerCase();
  const results = catalog.filter((entry) => (category === "All" || entry.category === category)
    && `${entry.name} ${entry.category} ${entry.detail}`.toLowerCase().includes(needle));
  const installed = servers.filter((server) => server.name.toLowerCase().includes(needle));

  return <div className="project-page market">
    <header className="flex flex-wrap items-start gap-4">
      <div className="min-w-0 flex-1">
        <h1>MCP servers</h1>
        <p className="mt-2 text-sm text-secondary">Connect outside tools once, then choose which ones each goal can use.</p>
      </div>
      <button className="button-secondary" onClick={() => setTab("custom")} type="button"><Plus size={14} />Add your own</button>
    </header>
    <div className="market-bar">
      <button aria-pressed={tab === "installed"} onClick={() => setTab("installed")} type="button">Installed <span>{servers.length}</span></button>
      <button aria-pressed={tab === "browse"} onClick={() => setTab("browse")} type="button">Marketplace <span>{catalog.length}</span></button>
      {tab !== "custom" && <label className="ml-auto flex items-center gap-2 rounded-md border border-line-strong px-2.5 text-tertiary"><Search aria-hidden="true" size={14} /><input aria-label="Search servers" className="w-36 bg-transparent py-2 text-xs text-primary outline-none" onChange={(event) => setQuery(event.target.value)} placeholder="Search servers" type="search" value={query} /></label>}
    </div>
    {error && <p className="error-banner" role="alert">{error}</p>}

    {tab === "installed" && (loading ? <p className="empty-row" role="status">Loading servers…</p> : installed.length ? <>
      <div className="mb-2 flex justify-end"><button className="button-secondary" disabled={checking.length > 0} onClick={() => installed.forEach((server) => void check(server.id))} type="button"><RefreshCw size={13} />Test all</button></div>
      <ul className="divide-y divide-line border-y border-line">{installed.map((server) => {
        const open = openId === server.id;
        return <li key={server.id}>
          <div className="flex min-h-16 items-center gap-3 py-2">
            <button aria-expanded={open} aria-label={`Settings for ${server.name}`} className="flex min-w-0 flex-1 items-center gap-3 text-left" onClick={() => setOpenId(open ? "" : server.id)} type="button">
              <ChevronRight aria-hidden="true" className={`shrink-0 text-tertiary ${open ? "rotate-90" : ""}`} size={14} />
              <ServerIcon id={server.id} />
              <span className="min-w-0"><strong className="block truncate text-sm font-medium">{server.name}</strong><Status busy={checking.includes(server.id)} server={server} /></span>
            </button>
            <label className="flex shrink-0 items-center gap-2 text-xs text-secondary"><input checked={server.defaultOn} onChange={(event) => void save(toSave(server, { defaultOn: event.target.checked }))} type="checkbox" />On for new goals</label>
            <button className="button-secondary" disabled={checking.includes(server.id)} onClick={() => void check(server.id)} type="button">Test</button>
          </div>
          {open && <ServerSettings key={server.id} onRemove={() => void remove(server)} onSave={save} server={server} />}
        </li>;
      })}</ul>
    </> : <p className="empty-row">{servers.length ? "No installed server matches your search." : "Nothing installed yet."} <button className="text-accent" onClick={() => setTab("browse")} type="button">Browse the marketplace</button></p>)}

    {tab === "browse" && <>
      <div className="filters">{categories.map((name) => <button aria-pressed={category === name} key={name} onClick={() => setCategory(name)} type="button">{name}</button>)}</div>
      <div className="server-grid">{results.map((entry) => {
        const added = servers.some((server) => server.id === entry.id);
        return <article key={entry.id}>
          <div className="flex items-center gap-3">
            <ServerIcon id={entry.id} />
            <div className="min-w-0 flex-1"><h2 className="truncate text-sm font-semibold">{entry.name}</h2><p className="text-xs text-tertiary">{access[entry.auth]}</p></div>
            {added ? <button aria-label={`Manage ${entry.name}`} className="button-secondary" onClick={() => { setQuery(""); setOpenId(entry.id); setTab("installed"); }} type="button">Manage</button>
              : <button aria-label={`Add ${entry.name}`} className="button-secondary" onClick={() => void install(entry)} type="button"><Plus size={13} />Add</button>}
          </div>
          <p className="mt-3 text-sm leading-5 text-secondary">{entry.detail}</p>
          {setup?.id === entry.id && !added && <SecretForm entry={entry} onCancel={() => setSetup(null)} onSubmit={(secrets) => void install(entry, secrets)} />}
        </article>;
      })}</div>
      {!results.length && <p className="empty-row">No matching servers. <button className="text-accent" onClick={() => { setQuery(""); setCategory("All"); }} type="button">Show all servers</button></p>}
    </>}

    {tab === "custom" && <CustomServer onCancel={() => setTab(servers.length ? "installed" : "browse")} onError={setError} onSave={async (items) => {
      for (const item of items) if (!await save(item, true)) return;
      setQuery(""); setTab("installed");
    }} />}
    <p className="mt-6 text-xs leading-5 text-tertiary">Works with Claude Code and Codex. Credentials stay in your system keychain. Connected services can receive project data.</p>
  </div>;
}

function Status({ busy, server }: { busy: boolean; server: McpServer }) {
  const check = server.lastCheck;
  const [label, color] = busy ? ["Testing the connection…", "text-accent"]
    : !check ? ["Not tested yet", "text-tertiary"]
    : check.status === "connected" ? [`Connected · ${check.message}`, "text-complete"]
    : check.status === "needs_auth" ? ["Needs sign-in", "text-waiting"] : ["Not working", "text-failed"];
  return <span className={`block truncate text-xs ${color}`} role="status">{label}</span>;
}

function ServerSettings({ onRemove, onSave, server }: { onRemove: () => void; onSave: (input: SaveServer, test?: boolean) => Promise<boolean>; server: McpServer }) {
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const check = server.lastCheck;
  const known = catalog.find((entry) => entry.id === server.id)?.secrets?.[0];
  const key = name || known?.name || (server.transport === "http" ? "Authorization" : "");
  return <div className="grid gap-4 pb-5 pl-[4.25rem] text-xs">
    {check?.status === "failed" && <pre className="max-h-32 overflow-auto whitespace-pre-wrap rounded-md bg-panel p-3 text-failed">{check.message}</pre>}
    {check?.status === "needs_auth" && <p className="text-waiting">{check.message} {server.transport === "http" && !server.secretNames.length && "Sign in when Claude Code or Codex asks during a goal, or save an access token below."}</p>}
    {check && check.tools.length > 0 && <details><summary className="text-secondary">{check.tools.length} tools</summary><p className="mt-2 leading-5 text-tertiary">{check.tools.join(", ")}</p></details>}
    <p className="select-text break-all text-tertiary">{server.url ?? [server.command, ...server.arguments].join(" ")}</p>
    <label className="flex items-start gap-2"><input checked={server.shareWithWorkers} className="mt-0.5" onChange={(event) => void onSave(toSave(server, { shareWithWorkers: event.target.checked }))} type="checkbox" /><span><strong className="block font-medium">Share with worker agents</strong><span className="text-tertiary">Off: only the planner can use it.</span></span></label>
    <label className="flex items-start gap-2"><input checked={server.autoApprove} className="mt-0.5" onChange={(event) => void onSave(toSave(server, { autoApprove: event.target.checked }))} type="checkbox" /><span><strong className="block font-medium">Use without asking</strong><span className="text-tertiary">Agents can call every tool here, including ones that change data.</span></span></label>
    <form className="grid gap-2" onSubmit={(event) => { event.preventDefault(); void onSave(toSave(server, { secrets: { [key]: credential(key, value) } }), true).then((saved) => { if (saved) { setValue(""); setName(""); } }); }}>
      <strong className="font-medium">Credentials</strong>
      {server.secretNames.map((saved) => <p className="flex items-center gap-2 text-secondary" key={saved}>{saved} · saved<button className="text-failed" onClick={() => void onSave(toSave(server, { secrets: { [saved]: "" } }), true)} type="button">Remove</button></p>)}
      <div className="flex flex-wrap gap-2">
        <input aria-label={server.transport === "http" ? "Header name" : "Variable name"} className="field w-44" onChange={(event) => setName(event.target.value)} placeholder={key || "VARIABLE_NAME"} value={name} />
        <input aria-label="Credential value" autoComplete="off" className="field min-w-40 flex-1" onChange={(event) => setValue(event.target.value)} placeholder={known?.label ?? "Token or key"} type="password" value={value} />
        <button className="button-secondary" disabled={!key || !value.trim()}>Save</button>
      </div>
    </form>
    <button className="button-secondary w-fit" onClick={onRemove} type="button"><Trash2 size={13} />Remove server</button>
  </div>;
}

function SecretForm({ entry, onCancel, onSubmit }: { entry: CatalogEntry; onCancel: () => void; onSubmit: (secrets: Record<string, string>) => void }) {
  const [values, setValues] = useState<Record<string, string>>({});
  const secrets = entry.secrets ?? [];
  return <form className="form-panel form-panel-flat mt-4" onSubmit={(event) => { event.preventDefault(); onSubmit(Object.fromEntries(secrets.filter((secret) => values[secret.name]?.trim()).map((secret) => [secret.name, credential(secret.name, values[secret.name])]))); }}>
    {secrets.map((secret) => <label key={secret.name}>{secret.label}<input autoComplete="off" autoFocus onChange={(event) => setValues({ ...values, [secret.name]: event.target.value })} required={secret.required} type="password" value={values[secret.name] ?? ""} /><a className="w-fit text-accent" href={secret.help} rel="noreferrer" target="_blank">Where to find it</a></label>)}
    <div className="flex gap-2"><button className="button-primary">Save and connect</button><button className="button-secondary" onClick={onCancel} type="button">Cancel</button></div>
  </form>;
}

function CustomServer({ onCancel, onError, onSave }: { onCancel: () => void; onError: (message: string) => void; onSave: (items: SaveServer[]) => Promise<void> }) {
  const [mode, setMode] = useState<"http" | "stdio" | "json">("http");
  const [name, setName] = useState("");
  const [address, setAddress] = useState("");
  const [parameters, setParameters] = useState("");
  const [json, setJson] = useState("");
  async function submit(event: React.FormEvent) {
    event.preventDefault(); onError("");
    if (mode === "json") {
      try { await onSave(parseConfig(json)); } catch (reason) { onError(reason instanceof SyntaxError ? "This is not valid JSON. Copy the whole block, including the outer braces." : message(reason)); }
      return;
    }
    const http = mode === "http";
    await onSave([{ name, transport: mode, url: http ? address : null, command: http ? null : address, arguments: http ? [] : parameters.split("\n").map((line) => line.trim()).filter(Boolean), defaultOn: false, shareWithWorkers: false, autoApprove: false, secrets: {}, create: true }]);
  }
  return <form className="form-panel max-w-2xl" onSubmit={submit}>
    <h2 className="text-sm font-medium">Add your own server</h2>
    <div className="filters !mb-0">{([["http", "Web address"], ["stdio", "Local command"], ["json", "Paste JSON"]] as const).map(([id, label]) => <button aria-pressed={mode === id} key={id} onClick={() => setMode(id)} type="button">{label}</button>)}</div>
    {mode === "json" ? <label>Configuration<textarea onChange={(event) => setJson(event.target.value)} placeholder={'{ "mcpServers": { "my-server": { "command": "npx", "args": ["-y", "my-server"] } } }'} required rows={8} value={json} /></label> : <>
      <label>Name<input onChange={(event) => setName(event.target.value)} placeholder="Team docs" required value={name} /></label>
      <label>{mode === "http" ? "Address" : "Command"}<input onChange={(event) => setAddress(event.target.value)} placeholder={mode === "http" ? "https://example.com/mcp" : "npx"} required value={address} /></label>
      {mode === "stdio" && <label>Arguments, one per line<textarea onChange={(event) => setParameters(event.target.value)} placeholder={"-y\nmy-mcp-server"} rows={3} value={parameters} /></label>}
    </>}
    {mode !== "http" && <p className="text-xs text-waiting">This runs a program on your computer. Only add servers you trust.</p>}
    <div className="flex gap-2"><button className="button-primary">Add and test</button><button className="button-secondary" onClick={onCancel} type="button">Cancel</button></div>
  </form>;
}

// People paste a bare token. The Authorization header also needs its scheme.
function credential(name: string, value: string) {
  const text = value.trim();
  return name.toLowerCase() === "authorization" && !/\s/.test(text) ? `Bearer ${text}` : text;
}
function message(error: unknown) {
  const text = error && typeof error === "object" && "message" in error ? String(error.message) : String(error);
  return /reading 'invoke'|command tools_\w+ not found/i.test(text) ? "Restart SubShell to finish updating, then open this page again." : text;
}
