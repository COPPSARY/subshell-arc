import entries from "../../../src-tauri/resources/mcp-catalog.json";

export type CheckResult = { status: "connected" | "needs_auth" | "failed"; message: string; tools: string[]; checkedAt: number };
export type McpServer = { id: string; name: string; transport: "http" | "stdio"; url: string | null; command: string | null; arguments: string[]; secretNames: string[]; defaultOn: boolean; shareWithWorkers: boolean; autoApprove: boolean; lastCheck: CheckResult | null };
export type SaveServer = Omit<McpServer, "id" | "secretNames" | "lastCheck"> & { id?: string; secrets: Record<string, string>; create?: boolean };
export type CatalogSecret = { name: string; label: string; prefix?: string; required: boolean; help: string };
export type CatalogEntry = { id: string; name: string; category: string; transport: "http" | "stdio"; url?: string; command?: string; arguments?: string[]; auth: "none" | "oauth" | "token"; detail: string; secrets?: CatalogSecret[] };

export const catalog = entries as CatalogEntry[];

export function toSave(server: McpServer, changes: Partial<SaveServer> = {}): SaveServer {
  const { id, name, transport, url, command, defaultOn, shareWithWorkers, autoApprove } = server;
  return { id, name, transport, url, command, arguments: server.arguments, defaultOn, shareWithWorkers, autoApprove, secrets: {}, ...changes };
}

export function fromCatalog(entry: CatalogEntry, secrets: Record<string, string>): SaveServer {
  return { id: entry.id, name: entry.name, transport: entry.transport, url: entry.url ?? null, command: entry.command ?? null, arguments: entry.arguments ?? [], defaultOn: false, shareWithWorkers: false, autoApprove: false, secrets, create: true };
}

// Accepts the JSON block that most server READMEs publish.
export function parseConfig(text: string): SaveServer[] {
  const root = JSON.parse(text) as Record<string, unknown>;
  const servers = (root.mcpServers ?? root.servers ?? root) as Record<string, { url?: unknown; command?: unknown; args?: unknown; env?: unknown; headers?: unknown }>;
  const found = Object.entries(servers).filter(([, value]) => value && typeof value === "object" && (typeof value.url === "string" || typeof value.command === "string"));
  if (!found.length) throw new Error("No server with a url or command was found in this JSON.");
  return found.map(([name, value]) => {
    const http = typeof value.url === "string";
    const secrets = Object.entries((http ? value.headers : value.env) ?? {}).map(([key, secret]) => [key, String(secret)]);
    return { name, transport: http ? "http" : "stdio", url: http ? String(value.url) : null, command: http ? null : String(value.command), arguments: Array.isArray(value.args) ? value.args.map(String) : [], defaultOn: false, shareWithWorkers: false, autoApprove: false, secrets: Object.fromEntries(secrets), create: true };
  });
}
