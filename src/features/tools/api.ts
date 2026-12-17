import { invoke } from "@tauri-apps/api/core";
import type { McpServer, SaveServer } from "./model";

export const listServers = () => invoke<{ items: McpServer[] }>("tools_list").then((page) => page.items);
export const saveServer = (input: SaveServer) => invoke<McpServer>("tools_save", { input });
export const removeServer = (id: string) => invoke<void>("tools_remove", { input: { id } });
export const checkServer = (id: string) => invoke<McpServer>("tools_check", { input: { id } });
