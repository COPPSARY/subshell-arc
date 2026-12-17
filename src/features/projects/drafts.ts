import { useState } from "react";

export function emptyGoal() {
  return {
    goal: "", providerId: "", images: [] as string[], servers: null as string[] | null, expanded: false,
    fields: { requirements: "", criteria: "", constraints: "", behavior: "", scenarios: "", commands: "" },
  };
}

// Keep unsent instructions in memory, scoped to the repository and the current app window.
export function useGoalDrafts() {
  return useState<Record<string, ReturnType<typeof emptyGoal>>>({});
}
