import { useEffect, useId, useRef } from "react";

// One delegated tooltip keeps lists of runs and files cheap to render.
export function Tooltips() {
  const id = useId();
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const tip = ref.current!;
    let target: HTMLElement | undefined;
    let timeout: number | undefined;
    let warmUntil = 0;
    let originalTitle = "";
    function hide() {
      window.clearTimeout(timeout);
      if (!tip.hidden) warmUntil = performance.now() + 500;
      tip.hidden = true;
      if (target) {
        const ids = (target.getAttribute("aria-describedby") || "").split(" ").filter((v) => v && v !== id);
        if (ids.length) target.setAttribute("aria-describedby", ids.join(" "));
        else target.removeAttribute("aria-describedby");
        if (originalTitle && !target.title) target.title = originalTitle;
      }
      target = undefined;
    }
    function enter(event: Event) {
      if (!(event.target instanceof Element)) return;
      const element = event.target.closest<HTMLElement>("[data-tip], button[title], button[aria-label], select[aria-label]");
      if (!element || element === target) return;
      if (event.type === "focusin" && !element.matches(":focus-visible")) return;
      if ("pointerType" in event && event.pointerType === "touch") return;
      hide();
      const label = element.dataset.tip || element.title || element.getAttribute("aria-label");
      if (!label) return;
      target = element;
      originalTitle = element.title;
      if (originalTitle) element.removeAttribute("title");
      function show() {
        if (!element?.isConnected || target !== element) return;
        tip.textContent = label;
        tip.hidden = false;
        const anchor = element.getBoundingClientRect();
        const { width, height } = tip.getBoundingClientRect();
        const side = element.closest("aside") && anchor.right + width + 12 < window.innerWidth;
        const x = side ? anchor.right + 9 : anchor.left + (anchor.width - width) / 2;
        const y = side ? anchor.top + (anchor.height - height) / 2 : anchor.top > height + 12 ? anchor.top - height - 7 : anchor.bottom + 7;
        tip.style.left = Math.max(8, Math.min(x, window.innerWidth - width - 8)) + "px";
        tip.style.top = Math.max(8, Math.min(y, window.innerHeight - height - 8)) + "px";
        element.setAttribute("aria-describedby", [element.getAttribute("aria-describedby"), id].filter(Boolean).join(" "));
      }
      if (event.type === "focusin" || performance.now() < warmUntil) show();
      else timeout = window.setTimeout(show, 3);
    }
    function leave(event: FocusEvent | PointerEvent) {
      if (target && event.target instanceof Node && target.contains(event.target)
        && !(event.relatedTarget instanceof Node && target.contains(event.relatedTarget))) hide();
    }
    const key = (event: KeyboardEvent) => { if (event.key === "Escape") hide(); };
    const controller = new AbortController();
    const options = { signal: controller.signal, capture: true };
    document.addEventListener("pointerover", enter, options);
    document.addEventListener("pointerout", leave, options);
    document.addEventListener("focusin", enter, options);
    document.addEventListener("focusout", leave, options);
    document.addEventListener("keydown", key, options);
    for (const name of ["scroll", "pointerdown", "click"]) document.addEventListener(name, hide, options);
    window.addEventListener("blur", hide, options);
    window.addEventListener("resize", hide, options);
    return () => { controller.abort(); hide(); };
  }, [id]);
  return <div ref={ref} role="tooltip" className="app-tooltip" id={id} hidden />;
}
