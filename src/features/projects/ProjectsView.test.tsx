import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { beforeEach, expect, it, vi } from "vitest";
import { getProjectStatus, listProjectFiles, listProjects } from "./api";
import { ProjectsView } from "./ProjectsView";

vi.mock("./api", () => ({ getProjectStatus: vi.fn(), listProjectFiles: vi.fn(), listProjects: vi.fn(), openProject: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeEach(() => {
  vi.mocked(listProjects).mockResolvedValue([{ id: "project-1", name: "subshell", path: "/tmp/subshell", lastOpenedAt: "now", git: { isRepository: true, branch: "main", revision: "abc", dirty: false } }]);
  vi.mocked(listProjectFiles).mockResolvedValue({ items: ["src/main.tsx", "README.md"], total: 2 });
  vi.mocked(getProjectStatus).mockResolvedValue({ isRepository: true, branch: "main", revision: "abc", dirty: false });
});

it("starts from one plain-language goal", async () => {
  const start = vi.fn().mockResolvedValue(undefined);
  render(<ProjectsView onStartGoal={start} />);
  fireEvent.change(await screen.findByLabelText("What do you want the agent to do?"), { target: { value: "Fix the flaky test" } });
  fireEvent.click(screen.getByRole("button", { name: "Start agent" }));
  await waitFor(() => expect(start).toHaveBeenCalledWith(expect.objectContaining({ id: "project-1" }), "Fix the flaky test", false));
});

it("shows files for the selected repository", async () => {
  render(<ProjectsView />);
  expect(await screen.findByText("src/main.tsx")).toBeTruthy();
  expect(screen.getByText("README.md")).toBeTruthy();
  expect(listProjectFiles).toHaveBeenCalledWith("project-1");
});

it("starts from committed HEAD without blocking on a dirty checkout", async () => {
  vi.mocked(listProjects).mockResolvedValueOnce([{ id: "project-1", name: "subshell", path: "/tmp/subshell", lastOpenedAt: "now", git: { isRepository: true, branch: "main", revision: "abc", dirty: true } }]);
  const start = vi.fn().mockResolvedValue(undefined);
  render(<ProjectsView onStartGoal={start} />);
  fireEvent.change(await screen.findByLabelText("What do you want the agent to do?"), { target: { value: "Fix it" } });
  fireEvent.click(screen.getByRole("button", { name: "Start agent" }));
  await waitFor(() => expect(start).toHaveBeenCalledWith(expect.anything(), "Fix it", true));
});

it("explains that a newly initialized repository needs its first commit", async () => {
  vi.mocked(listProjects).mockResolvedValueOnce([{ id: "project-1", name: "new-project", path: "/tmp/new-project", lastOpenedAt: "now", git: { isRepository: true, branch: "main", revision: null, dirty: false } }]);

  render(<ProjectsView onStartGoal={vi.fn()} />);

  expect(await screen.findByText(/repository has no commits yet/i)).toBeTruthy();
  expect(screen.queryByText(/Git is required/i)).toBeNull();
  expect(screen.queryByRole("button", { name: "Start agent" })).toBeNull();
});

it("turns a missing desktop backend into an actionable error", async () => {
  vi.mocked(listProjects).mockRejectedValueOnce(new TypeError("Cannot read properties of undefined (reading 'invoke')"));

  render(<ProjectsView />);

  expect((await screen.findByRole("alert")).textContent).toContain("Restart the desktop app, then try again");
});

it("hands reviewed criteria and checks to task creation", async () => {
  const start = vi.fn().mockResolvedValue(undefined);
  render(<ProjectsView onStartGoal={start} />);
  fireEvent.change(await screen.findByLabelText("What do you want the agent to do?"), { target: { value: "Fix forms" } });
  fireEvent.click(screen.getByRole("button", { name: "Specification" }));
  fireEvent.change(screen.getByLabelText("Acceptance criteria"), { target: { value: "Keyboard input\nKeyboard input" } });
  fireEvent.change(screen.getByLabelText("Verification commands"), { target: { value: "npm test\nnpm run build" } });
  fireEvent.click(screen.getByRole("button", { name: "Start agent" }));
  await waitFor(() => expect(start).toHaveBeenCalledWith(expect.anything(), "Fix forms", false, expect.objectContaining({
    criteria: ["Keyboard input"], commands: ["npm test", "npm run build"],
  })));
});

it("splits a pasted brief without making pasted commands executable", async () => {
  render(<ProjectsView onStartGoal={vi.fn()} />);
  const goal = await screen.findByLabelText("What do you want the agent to do?") as HTMLTextAreaElement;
  fireEvent.change(goal, { target: { value: "Add search\nAcceptance criteria:\n- Finds partial titles\nConstraints: local only\nTest scenarios: npm test" } });
  fireEvent.click(screen.getByRole("button", { name: "Specification" }));
  expect(goal.value).toBe("Add search");
  expect((screen.getByLabelText("Acceptance criteria") as HTMLTextAreaElement).value).toBe("Finds partial titles");
  expect((screen.getByLabelText("Technical constraints") as HTMLTextAreaElement).value).toBe("local only");
  expect((screen.getByLabelText("Verification commands") as HTMLTextAreaElement).value).toBe("");
});

it("fills a template without overwriting user requirements or silently adding commands", async () => {
  const start = vi.fn().mockResolvedValue(undefined);
  render(<ProjectsView onStartGoal={start} />);
  const goal = await screen.findByLabelText("What do you want the agent to do?");
  fireEvent.change(goal, { target: { value: "Fix account switching" } });
  fireEvent.click(screen.getByRole("button", { name: "Specification" }));
  fireEvent.change(screen.getByLabelText("Technical constraints"), { target: { value: "Use the existing API" } });
  fireEvent.click(screen.getByRole("button", { name: "View all 10" }));
  fireEvent.click(screen.getByRole("button", { name: "Fix a bug" }));
  expect((screen.getByLabelText("Acceptance criteria") as HTMLTextAreaElement).value).toMatch(/regression test/);
  expect((screen.getByLabelText("Verification commands") as HTMLTextAreaElement).value).toBe("");
  fireEvent.keyDown(goal, { key: "Enter" });
  expect(start).not.toHaveBeenCalled();
  fireEvent.keyDown(goal, { key: "Enter", ctrlKey: true });
  await waitFor(() => expect(start).toHaveBeenCalledWith(expect.anything(), expect.stringContaining("Fix account switching"), false, expect.objectContaining({
    constraints: ["Use the existing API"], commands: [],
  })));
});
