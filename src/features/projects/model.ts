export type GitStatus = { isRepository: boolean; branch: string | null; revision: string | null; dirty: boolean };
export type Project = { id: string; name: string; path: string; lastOpenedAt: string; git: GitStatus };

export type GoalSpec = {
  criteria: string[];
  commands: string[];
  constraints: string[];
  planner?: { providerId: string; images: string[]; servers: string[] };
};
