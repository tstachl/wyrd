#!/usr/bin/env bun
// Host-side captures for the mock-states preview (`preview:shots`).
// Same components as the app, fixture answers only — the PNGs are
// review evidence, never asserted in CI. Replaces the deleted
// Tart Safari-preview leg: these states render on the host in
// milliseconds instead of behind a VM boot.
//
// Usage (from `apps/desktop/`):
//   bun run shots:capture [--out <dir>]
//
// One-time prerequisite: a headless browser for the local
// Playwright copy:
//   bunx playwright install --only-shell chromium
//
// Output defaults to a timestamped dir under TMPDIR; pass --out
// to choose elsewhere. Each shot targets one section element at
// full height (no viewport clipping); dialog shots use the
// viewport because portals render outside the section. Menus open
// by name, dialogs by menu item, dirty/validation states by filling
// the Storage limit input — then Escape closes whatever opened
// before the next shot. A 720 px full-page pass proves the narrow
// reflow.

import { spawn, type ChildProcess } from "node:child_process";
import { mkdirSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "playwright";

// `?open=1` renders every disclosure and ⋯ menu open, so shots
// show the content with zero clicks (click-driving the live
// page flakes against its refresh timers).
const BASE = "http://localhost:8123/shots.html?open=1";

interface Shot {
  section: string;
  file: string;
  /** Expand a collapsed list before the shot (the large roster's Show-all). */
  expand?: string;
  /** Open a ⋯ menu before the shot; a menu-only shot shows the open menu. */
  menu?: string;
  /** Pick a menu item after opening the menu. A dialog shot shows the dialog. */
  item?: string;
  /** Click a plain button before the shot (the Remove-drive dialog). */
  button?: string;
  /** Fill labeled inputs before the shot (dirty/validation/paste fixtures). */
  fill?: { label: string; text: string };
  /** Press Tab after filling, so blur validation runs before the shot. */
  blur?: boolean;
  /** Portals render outside the section, so dialog shots need the viewport. */
  viewport?: boolean;
  /** Included in the `--dark` light/dark proof pair. */
  dark?: boolean;
}

const SHOTS: Shot[] = [
  { section: "locked", file: "01-locked.png" },
  { section: "unavailable-stopped", file: "02-unavailable-stopped.png" },
  { section: "unavailable-missing", file: "03-unavailable-missing.png" },
  { section: "first-run", file: "04-status-first-run.png", dark: true },
  { section: "diverged", file: "05-status-diverged.png" },
  { section: "incomplete", file: "06-status-incomplete.png" },
  { section: "paused", file: "07-status-paused.png" },
  { section: "syncing", file: "08-status-syncing.png" },
  { section: "devices-owner", file: "09-devices-owner.png", dark: true },
  { section: "devices-owner", file: "10-devices-owner-menu.png", menu: "More device actions" },
  {
    section: "devices-owner",
    file: "11-devices-pasted.png",
    fill: {
      label: "Paste pairing material (optional)",
      text: `${"b".repeat(64)}\n${"c".repeat(64)}\nField laptop`,
    },
  },
  { section: "devices-large", file: "12-devices-row-menu.png", expand: "Show all 12", menu: "Row actions for ffffffff…" },
  { section: "devices-reader", file: "13-devices-reader.png" },
  {
    section: "devices-invited",
    file: "14-devices-invited.png",
    menu: "Row actions for bbbbbbbb…",
    item: "Reissue invitation…",
    viewport: true,
  },
  { section: "devices-unknown", file: "15-devices-unknown.png" },
  {
    section: "devices-large",
    file: "16-devices-large.png",
    expand: "Show all 12",
    menu: "Row actions for ffffffff…",
    item: "Remove…",
    viewport: true,
  },
  {
    section: "devices-owner",
    file: "17-devices-make-owner.png",
    menu: "Row actions for bbbbbbbb…",
    item: "Make owner…",
    viewport: true,
  },
  {
    section: "devices-invited",
    file: "18-devices-forget.png",
    menu: "Row actions for bbbbbbbb…",
    item: "Forget invitation…",
    viewport: true,
  },
  {
    section: "devices-owner",
    file: "19-devices-rotated.png",
    menu: "More device actions",
    item: "Rotate epoch secret",
  },
  { section: "settings-reading", file: "20-settings-reading.png" },
  { section: "storage", file: "21-settings-unread.png" },
  { section: "settings-loaded", file: "22-settings-loaded.png" },
  { section: "settings-loaded", file: "23-settings-export.png", button: "Export…" },
  {
    section: "settings-loaded",
    file: "24-settings-dirty.png",
    fill: { label: "Storage limit", text: "5" },
  },
  {
    section: "settings-loaded",
    file: "25-settings-validation.png",
    fill: { label: "Storage limit", text: "abc" },
    blur: true,
  },
  {
    section: "settings-loaded",
    file: "26-settings-remove.png",
    button: "Remove drive…",
    viewport: true,
  },
  {
    section: "devices-owner",
    file: "28-pairing-display.png",
    menu: "More device actions",
    item: "Write pairing material…",
    button: "Show pairing material",
  },
  { section: "add-drive-first-run", file: "29-add-drive-first-run.png" },
  { section: "add-drive-fix", file: "30-add-drive-fix.png" },
  { section: "adopt-drive", file: "31-adopt-drive.png" },
  { section: "settings-identity", file: "32-settings-identity.png" },
];

function outDir(): string {
  const flag = process.argv.indexOf("--out");
  const override = flag !== -1 ? process.argv[flag + 1] : undefined;
  if (override !== undefined) {
    return override;
  }
  const stamp = new Date().toISOString().replace(/[:.]/g, "-");
  return join(tmpdir(), `wyrd-shots-captures-${stamp}`);
}

/** `--dark` captures the light/dark proof pair only (first-run plus
 * owner roster) with a dark scheme instead of the full matrix. */
function darkOnly(): boolean {
  return process.argv.includes("--dark");
}

/** `--sections a,b` captures only those section ids instead of
 * the whole page — one viewport shot each, nothing truncated. */
function onlySections(): string[] | null {
  const flag = process.argv.indexOf("--sections");
  const value = flag !== -1 ? process.argv[flag + 1] : undefined;
  if (value === undefined || value === "") return null;
  return value.split(",").map((part) => part.trim()).filter((part) => part !== "");
}

/** `--width 720` narrows the section viewport (default 1280). */
function viewportWidth(): number {
  const flag = process.argv.indexOf("--width");
  const value = flag !== -1 ? process.argv[flag + 1] : undefined;
  const parsed = value === undefined ? Number.NaN : Number.parseInt(value, 10);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : 1280;
}

async function waitForServer(url: string, tries = 60): Promise<void> {
  for (let i = 0; i < tries; i += 1) {
    try {
      const res = await fetch(url);
      if (res.ok) return;
    } catch {
      // Not up yet.
    }
    await new Promise((resolve) => setTimeout(resolve, 500));
  }
  throw new Error(`preview server never answered at ${url}`);
}

async function main(): Promise<void> {
  const out = outDir();
  mkdirSync(out, { recursive: true });

  const server: ChildProcess = spawn("bun", ["run", "preview:shots"], {
    cwd: join(import.meta.dir, ".."),
    stdio: "ignore",
  });
  const stop = () => {
    server.kill();
  };
  process.on("exit", stop);
  process.on("SIGINT", () => {
    stop();
    process.exit(130);
  });

  let failures = 0;
  try {
    await waitForServer(BASE);
    const browser = await chromium.launch();
    const dark = darkOnly();
    const width = viewportWidth();
    const picked = onlySections();
    if (picked !== null) {
      const known = new Set(SHOTS.map((shot) => shot.section));
      for (const id of picked) {
        if (!known.has(id)) throw new Error(`unknown section: ${id}`);
      }
    }
    const shots = dark
      ? SHOTS.filter((shot) => shot.dark === true)
      : picked !== null
        ? SHOTS.filter((shot) => picked.includes(shot.section))
        : SHOTS;
    const suffix = dark ? "-dark" : width === 1280 ? "" : `-w${width}`;
    try {
      const desktop = await browser.newContext({
        viewport: { width: dark ? 1280 : width, height: 900 },
        ...(dark ? { colorScheme: "dark" as const } : {}),
      });
      const page = await desktop.newPage();
      for (const shot of shots) {
        await page.goto(`${BASE}#${shot.section}`);
        await page.waitForTimeout(800);
        const scope = page.locator(`section#${shot.section}`);
        if (shot.expand !== undefined) {
          await scope.getByRole("button", { name: shot.expand }).click({ timeout: 5000 }).catch(() => {});
          await page.waitForTimeout(200);
        }
        if (shot.menu !== undefined) {
          await scope.getByRole("button", { name: shot.menu }).click({ timeout: 5000 }).catch(() => {});
          await page.waitForTimeout(200);
        }
        if (shot.item !== undefined) {
          await scope.getByRole("menuitem", { name: shot.item }).click({ timeout: 5000 }).catch(() => {});
          await page.waitForTimeout(300);
        }
        if (shot.button !== undefined) {
          // Dialogs portal outside their section, so a button
          // inside an open dialog misses the section scope —
          // fall back to the page in that case.
          const scoped = scope.getByRole("button", { name: shot.button });
          const target = (await scoped.count()) > 0 ? scoped : page.getByRole("button", { name: shot.button });
          await target.first().click({ timeout: 5000 }).catch(() => {});
          await page.waitForTimeout(300);
        }
        if (shot.fill !== undefined) {
          await scope
            .getByRole("textbox", { name: shot.fill.label })
            .fill(shot.fill.text, { timeout: 5000 })
            .catch(() => {});
          await page.waitForTimeout(300);
        }
        if (shot.blur === true) {
          // Leave the field so blur validation runs before the shot.
          await page.keyboard.press("Tab").catch(() => {});
          await page.waitForTimeout(300);
        }
        const file = join(out, shot.file.replace(/\.png$/, `${suffix}.png`));
        if (shot.viewport === true) {
          await page.screenshot({ path: file });
        } else {
          // Element shots capture the full section height — the
          // 900 px viewport no longer clips long fixtures.
          await scope.screenshot({ path: file });
        }
        if (shot.item !== undefined || shot.button !== undefined) {
          // Dialogs portal out of the section: Escape closes the
          // dialog (the menu already shut itself on pick).
          await page.keyboard.press("Escape").catch(() => {});
          await page.waitForTimeout(200);
        } else if (shot.menu !== undefined) {
          // Menu-only shot: the inline menu stays open for the shot,
          // so toggle its own trigger shut again afterwards — a bare
          // Escape would not reach it.
          await scope.getByRole("button", { name: shot.menu }).click({ timeout: 5000 }).catch(() => {});
          await page.waitForTimeout(200);
        }
        const bytes = statSync(file).size;
        if (bytes > 0) {
          console.log(`shot ${shot.file} (${bytes} bytes)`);
        } else {
          console.log(`shot ${shot.file} FAILED (empty)`);
          failures += 1;
        }
      }
      await desktop.close();

      if (!dark && picked === null) {
        const narrow = await browser.newContext({ viewport: { width: 720, height: 900 } });
        const narrowPage = await narrow.newPage();
        await narrowPage.goto(BASE);
        await narrowPage.waitForTimeout(800);
        const narrowFile = join(out, "27-narrow-720.png");
        await narrowPage.screenshot({ path: narrowFile, fullPage: true });
        const narrowBytes = statSync(narrowFile).size;
        if (narrowBytes > 0) {
          console.log(`shot 27-narrow-720.png (${narrowBytes} bytes)`);
        } else {
          console.log("shot 25-narrow-720.png FAILED (empty)");
          failures += 1;
        }
        await narrow.close();
      }
    } finally {
      await browser.close();
    }
  } finally {
    stop();
  }

  console.log(`captures in ${out}`);
  if (failures > 0) {
    console.log(`TOTAL_FAILURES=${failures}`);
    process.exit(1);
  }
}

await main();
