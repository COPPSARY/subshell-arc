import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";
import { ProviderIcon } from "./ProviderIcon";
import mark from "./antigravity.svg";

it.each(["Gemini CLI", "gemini", "Antigravity"])("uses the supplied mark for %s", (name) => {
  render(<ProviderIcon name={name} size={18} />);
  const image = screen.getByRole("img", { name: name + " provider" });
  const symbol = image.firstElementChild as HTMLElement;
  expect(symbol.style.mask).toContain(mark);
  expect(symbol.style.width).toBe("18px");
});
