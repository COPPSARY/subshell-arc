import { BarChart3, BookOpen, BrainCircuit, Bug, ClipboardList, Cloud, Code2, Component, CreditCard, Database, FlaskConical, Globe, Palette, Plug, Rocket, SearchCode, ShieldCheck, type LucideIcon } from "lucide-react";
import Cloudflare from "@lobehub/icons/es/Cloudflare/components/Mono";
import Exa from "@lobehub/icons/es/Exa/components/Mono";
import Figma from "@lobehub/icons/es/Figma/components/Mono";
import Github from "@lobehub/icons/es/Github/components/Mono";
import HuggingFace from "@lobehub/icons/es/HuggingFace/components/Mono";
import Notion from "@lobehub/icons/es/Notion/components/Mono";
import Railway from "@lobehub/icons/es/Railway/components/Mono";
import Vercel from "@lobehub/icons/es/Vercel/components/Mono";
import { catalog } from "./model";

const brands = { github: Github, figma: Figma, vercel: Vercel, railway: Railway, notion: Notion, cloudflare: Cloudflare, "cloudflare-docs": Cloudflare, exa: Exa, "hugging-face": HuggingFace };
const specific: Record<string, LucideIcon> = { semgrep: ShieldCheck, jam: Bug, posthog: BarChart3, shadcn: Component, grep: SearchCode };
const byCategory: Record<string, LucideIcon> = { Code: Code2, Docs: BookOpen, Testing: FlaskConical, Monitoring: Bug, Design: Palette, Planning: ClipboardList, Data: Database, Deployment: Rocket, Business: CreditCard, Search: Globe, AI: BrainCircuit };

export function ServerIcon({ id }: { id: string }) {
  const category = catalog.find((entry) => entry.id === id)?.category ?? "";
  const Icon = brands[id as keyof typeof brands] ?? specific[id] ?? byCategory[category] ?? (id.includes("cloud") ? Cloud : Plug);
  return <span aria-hidden="true" className="server-icon"><Icon size={18} /></span>;
}
