import { useEffect, useState } from "react";
import { readRunOutputTail } from "./api";

export function BackgroundLog({ id }: { id: string }) {
  const [text, setText] = useState("");
  useEffect(() => {
    let closed = false;
    let timer: number;
    async function refresh() {
      try {
        if (!document.hidden) {
          const { bytes } = await readRunOutputTail(id);
          if (!closed) setText(new TextDecoder().decode(new Uint8Array(bytes)));
        }
      } catch {
        if (!closed) setText("Run log unavailable.");
      } finally {
        if (!closed) timer = window.setTimeout(refresh, 1500);
      }
    }
    void refresh();
    return () => { closed = true; window.clearTimeout(timer); };
  }, [id]);
  return <pre className="h-full overflow-auto p-4 text-xs leading-5 whitespace-pre-wrap break-all text-secondary">{text || "Waiting for the first update…"}</pre>;
}
