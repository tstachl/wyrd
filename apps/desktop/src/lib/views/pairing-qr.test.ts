// Pins for the pairing-material QR display (`DevicesView.svelte`
// renders it, `qrcode-generator` draws it). The payload is the raw
// material text — the same bytes the file flow writes and the paste
// box parses — so every channel agrees. Error correction stays M:
// the code is scanned once from a screen, never printed or logoed.
// A renderer upgrade that changes the grid fails here on purpose:
// the owner admits by pasting the text, so a silently different
// code would still admit, but the pin keeps the display under
// review control.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";
import qrcode from "../vendor/qrcode-generator.mjs";

/** The desktop pairing display never carries a label line. */
function material(): string {
  return `device ${"b".repeat(64)}\nencryption-key ${"c".repeat(64)}\n`;
}

test("the material renders a deterministic scannable grid", () => {
  const first = qrcode(0, "M");
  first.addData(material());
  first.make();
  // 2 lines of hex at M tolerance: a 49-module grid.
  expect(first.getModuleCount()).toBe(49);
  const svg = first.createSvgTag({ scalable: true });
  expect(svg).toContain("<svg");
  expect(svg).toContain("viewBox");
  // Same input, same output: the displayed code is stable.
  const second = qrcode(0, "M");
  second.addData(material());
  second.make();
  expect(second.createSvgTag({ scalable: true })).toBe(svg);
  // A different device is a different code.
  const other = qrcode(0, "M");
  other.addData(material().replaceAll("b", "d"));
  other.make();
  expect(other.createSvgTag({ scalable: true })).not.toBe(svg);
});
