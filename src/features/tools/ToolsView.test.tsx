import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { checkServer, listServers, saveServer } from "./api";
import { catalog, parseConfig, type McpServer } from "./model";
import { ToolsView } from "./ToolsView";

vi.mock("./api", () => ({ listServers: vi.fn(), saveServer: vi.fn(), removeServer: vi.fn(), checkServer: vi.fn() }));

const server = (values: Partial<McpServer> = {}): McpServer => ({ id: "linear", name: "Linear", transport: "http", url: "https://mcp.linear.app/mcp", command: null, arguments: [], secretNames: [], defaultOn: false, shareWithWorkers: false, autoApprove: false, lastCheck: null, ...values });

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(listServers).mockResolvedValue([]);
  vi.mocked(saveServer).mockImplementation(async (input) => server({ ...input, id: input.id ?? "custom", secretNames: Object.keys(input.secrets) }));
  vi.mocked(checkServer).mockImplementation(async (id) => server({ id, name: id, lastCheck: { status: "needs_auth", message: "Reachable. The server asks you to sign in.", tools: [], checkedAt: 1 } }));
});

it("renders the whole catalog and tests a server right after adding it", async () => {
  render(<ToolsView />);
  expect(screen.getAllByRole("article")).toHaveLength(catalog.length);
  fireEvent.change(screen.getByRole("searchbox"), { target: { value: "linear" } });
  fireEvent.click(screen.getByRole("button", { name: "Add Linear" }));
  await waitFor(() => expect(checkServer).toHaveBeenCalledWith("linear"));
  fireEvent.click(await screen.findByRole("button", { name: "Manage Linear" }));
  expect(await screen.findByText("Needs sign-in")).toBeTruthy();
  expect(screen.queryByText(/^Connected/)).toBeNull();
});

it("asks for a required key and sends it with the right scheme", async () => {
  render(<ToolsView />);
  fireEvent.click(screen.getByRole("button", { name: "Add GitHub" }));
  expect(saveServer).not.toHaveBeenCalled();
  fireEvent.change(await screen.findByLabelText(/Personal access token/), { target: { value: "marker" } });
  fireEvent.click(screen.getByRole("button", { name: "Save and connect" }));
  await waitFor(() => expect(saveServer).toHaveBeenCalledWith(expect.objectContaining({ id: "github", secrets: { Authorization: "Bearer marker" } })));
});

it("changes one setting without resending credentials", async () => {
  vi.mocked(listServers).mockResolvedValue([server({ secretNames: ["Authorization"] })]);
  render(<ToolsView />);
  fireEvent.click(await screen.findByLabelText("On for new goals"));
  await waitFor(() => expect(saveServer).toHaveBeenCalledWith(expect.objectContaining({ id: "linear", defaultOn: true, secrets: {} })));
});

it("reads a pasted README configuration", () => {
  const [local, hosted] = parseConfig('{"mcpServers":{"files":{"command":"npx","args":["-y","files"],"env":{"KEY":"v"}},"docs":{"url":"https://docs.test/mcp"}}}');
  expect(local).toMatchObject({ name: "files", transport: "stdio", arguments: ["-y", "files"], secrets: { KEY: "v" } });
  expect(hosted).toMatchObject({ transport: "http", url: "https://docs.test/mcp" });
  expect(() => parseConfig("{}")).toThrow(/No server/);
});
