import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { Tooltips } from "./Tooltips";

it("delays first hover, switches immediately, and dismisses with Escape", () => {
  vi.useFakeTimers();
  try {
    render(<><button data-tip="First hint">First</button><button data-tip="Next hint">Next</button><Tooltips /></>);
    const first = screen.getByText("First");
    const next = screen.getByText("Next");
    fireEvent.pointerOver(first);
    expect(screen.queryByRole("tooltip")).toBeNull();
    act(() => vi.advanceTimersByTime(3));
    expect(screen.getByRole("tooltip").textContent).toBe("First hint");
    fireEvent.pointerOut(first, { relatedTarget: next });
    fireEvent.pointerOver(next);
    expect(screen.getByRole("tooltip").textContent).toBe("Next hint");
    expect(first.hasAttribute("aria-describedby")).toBe(false);
    fireEvent.keyDown(document, { key: "Escape" });
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(next.hasAttribute("aria-describedby")).toBe(false);
  } finally { vi.useRealTimers(); }
});
