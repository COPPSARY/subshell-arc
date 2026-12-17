import ClaudeCode from "@lobehub/icons/es/ClaudeCode/components/Mono";
import Codex from "@lobehub/icons/es/Codex/components/Mono";
import { Bot } from "lucide-react";
import antigravityMark from "./antigravity.svg";

function Antigravity({ size }: { size: number }) {
  const mask = `url("${antigravityMark}") center / contain no-repeat`;
  return <span aria-hidden="true" style={{ width: size, height: size, backgroundColor: "currentColor", mask, WebkitMask: mask }} />;
}

type Props = { name: string; size?: number; className?: string; "aria-hidden"?: boolean | "true" | "false" };

export function ProviderIcon({ name, size = 16, className, "aria-hidden": decorative }: Props) {
  const hidden = decorative === true || decorative === "true";
  const normalized = name.toLowerCase();
  const Icon = normalized.includes("claude") ? ClaudeCode
    : normalized.includes("codex") ? Codex
    : /gemini|antigravity/.test(normalized) ? Antigravity
    : Bot;
  return <span aria-hidden={hidden || undefined} aria-label={hidden ? undefined : `${name} provider`} className={`inline-grid shrink-0 place-items-center ${className ?? ""}`} role={hidden ? undefined : "img"}><Icon aria-hidden="true" size={size} /></span>;
}
