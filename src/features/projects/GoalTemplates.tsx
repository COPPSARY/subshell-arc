import { useState } from "react";
import { ArrowUpRight, Bug, Component, Database, Gauge, Keyboard, Layers, Network, Rocket, ShieldCheck, TestTube2 } from "lucide-react";

const templates = [
  [Layers, "Build a feature", "Implement a small feature end to end", "Include loading, empty and error states.", "The main workflow succeeds with realistic data.\nInvalid input produces a clear recovery step.", "Exercise the happy path, empty state and a failed request."],
  [Bug, "Fix a bug", "Reproduce a reported bug and fix the cause", "Capture a failing regression test before editing the implementation.", "The regression test fails before the fix and passes after it.\nAdjacent workflows still pass.", "Reproduce with minimal input, then repeat the original workflow."],
  [Component, "Refine a screen", "Improve the layout and interaction of a screen", "Reuse existing components and visual conventions.", "The primary action is easy to find.\nLabels and controls fit at narrow and wide widths.", "Check keyboard navigation, long text and empty states at both sizes."],
  [TestTube2, "Add coverage", "Cover an important workflow with automated tests", "Use the existing test runner and deterministic fixtures.", "Tests detect an incorrect result.\nRepeated runs give the same result.", "Run the focused tests twice and check the surrounding suite."],
  [Network, "Build an API", "Implement and test an API endpoint", "Define the request, response and error contract before coding.", "Valid requests return the documented response.\nInvalid requests leave stored data unchanged.", "Exercise a valid, malformed and unauthorized request."],
  [Rocket, "Prepare a release", "Check release readiness and prepare a deployment plan", "Inspect deployment settings and document rollback steps.", "The production build is checked.\nMissing configuration is listed without secret values.", "Run a local build and smoke test. Do not deploy or publish."],
  [Gauge, "Improve performance", "Find and remove a measurable bottleneck", "Record a baseline and repeat the same workload after the change.", "Before and after measurements use the same input.\nExisting behavior is preserved.", "Compare cold and warm runs on a fixed fixture."],
  [Keyboard, "Check accessibility", "Make a workflow usable from the keyboard", "Provide accessible names and predictable focus order.", "Every action works without a mouse.\nFocus stays visible and returns after closing dialogs.", "Navigate with Tab, Shift+Tab, Enter and Escape."],
  [Database, "Change a schema", "Add a backwards-compatible database migration", "Use the existing migration framework and disposable data.", "A fresh database initializes.\nExisting fixture records survive the upgrade.", "Apply the migration to empty and populated test databases."],
  [ShieldCheck, "Review a change", "Independently verify a change against its requirements", "Collect reproducible evidence and classify missing checks.", "Each criterion has a result and evidence.\nFailures include the smallest reproduction.", "Run relevant checks and exercise a boundary case."],
] as const;

export type Starter = { title: string; requirements: string; criteria: string; scenarios: string };

export function GoalTemplates({ onPick }: { onPick: (starter: Starter) => void }) {
  const [all, setAll] = useState(false);
  return <section className="starter-section">
    <div className="mb-3 flex items-center justify-between">
      <h3 className="text-sm font-medium">Start from a template</h3>
      <button type="button" aria-expanded={all} className="text-xs text-tertiary hover:text-primary" onClick={() => setAll(!all)} data-tip="Browse reusable engineering specifications">{all ? "Show fewer" : "View all " + templates.length}</button>
    </div>
    <div className="starter-grid">
      {templates.slice(0, all ? templates.length : 4).map(([Icon, name, title, requirements, criteria, scenarios]) =>
        <button key={name} type="button" data-tip={title} onClick={() => onPick({ title, requirements, criteria, scenarios })}>
          <Icon size={16} strokeWidth={1.7} /><span>{name}</span><ArrowUpRight size={13} />
        </button>)}
    </div>
  </section>;
}
