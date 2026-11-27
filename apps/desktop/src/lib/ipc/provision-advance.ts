// Bounded post-create observation. The CLI writes the registry before it
// exits, but the immediate read can still see the old file. A small,
// read-only retry closes that window without re-running the operation.

import { listDrives } from "./operations.js";
import type { ProvisionReport, RegistryState } from "./results.js";
import {
  shouldAdvanceAfterProvision,
  shouldRereadAfterProvision,
} from "../views/format.js";

export const CREATE_REREAD_ATTEMPTS = 3;
export const CREATE_REREAD_DELAY_MS = 100;

type Read = () => Promise<RegistryState>;
type Delay = (ms: number) => Promise<void>;

const defaultDelay: Delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Re-read the registry until a completed create is observed or the
 * bounded attempts run out. Refused, held and unknown outcomes are
 * never re-read; a failed read keeps the last report. No CLI command
 * is re-invoked — only the authoritative registry file is read again.
 */
export async function observeAfterCreate(
  report: ProvisionReport,
  driveDir: string,
  read: Read = listDrives,
  delay: Delay = defaultDelay,
): Promise<ProvisionReport> {
  let current = report;
  for (let attempt = 0; attempt < CREATE_REREAD_ATTEMPTS; attempt += 1) {
    if (!shouldRereadAfterProvision(current, driveDir)) break;
    if (attempt > 0) await delay(CREATE_REREAD_DELAY_MS);
    try {
      current = { ...current, observed: await read() };
    } catch {
      break;
    }
    if (shouldAdvanceAfterProvision(current, driveDir)) break;
  }
  return current;
}
