import { ToolsView } from "../features/tools";
import { Blocks, Bot, FolderGit2, LayoutDashboard, ListTodo, PlugZap, ScrollText } from "lucide-react";
import { ProjectsView } from "../features/projects";
import { ProvidersView } from "../features/providers";
import { AgentsView } from "../features/runs";
import { TasksView } from "../features/tasks";
import { TimelineView } from "../features/timeline";
import { WorkspaceView } from "../features/workspace";

export const destinations = [
  { name: "Projects", tip: "Open a repository or start a new goal", icon: FolderGit2, view: ProjectsView },
  { name: "Workspace", tip: "Find work and manage agent settings", icon: LayoutDashboard, view: WorkspaceView },
  { name: "Activity", tip: "Inspect the history of changes and checks", icon: ScrollText, view: TimelineView },
  { name: "Tasks", tip: "Track work, review plans and verify changes", icon: ListTodo, view: TasksView },
  { name: "Agents", tip: "See running agents and open their logs", icon: Bot, view: AgentsView },
  { name: "Providers", tip: "Connect CLI accounts and manage credentials", icon: PlugZap, view: ProvidersView },
  { name: "MCP tools", tip: "Browse the MCP marketplace and manage your tools", icon: Blocks, view: ToolsView },
] as const;

export type DestinationName = (typeof destinations)[number]["name"];
