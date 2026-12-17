// Split explicit requirements locally. Never turn pasted text into executable commands.
export function draftSpecification(input: string) {
  const fields = { requirements: "", criteria: "", constraints: "", behavior: "", scenarios: "", commands: "" };
  const [goal, ...lines] = input.trim().split(/\n+/);
  let section: Exclude<keyof typeof fields, "commands"> = "requirements";
  for (const raw of lines) {
    const line = raw.trim().replace(/^[-*#]+\s*/, "");
    const match = /^(acceptance criteria|constraints|technical constraints|test scenarios|expected behavior|requirements|functional requirements)\s*:?\s*$/i.exec(line)
      ?? /^(acceptance criteria|constraints|technical constraints|test scenarios|expected behavior|requirements|functional requirements)\s*:\s*(.+)$/i.exec(line);
    if (match) {
      const label = match[1].toLowerCase();
      section = label.endsWith("constraints") ? "constraints" : label === "test scenarios" ? "scenarios"
        : label === "expected behavior" ? "behavior" : label === "acceptance criteria" ? "criteria" : "requirements";
    }
    const content = match ? match[2] : line;
    if (content) fields[section] = [fields[section], content].filter(Boolean).join("\n");
  }
  return { goal, fields };
}
