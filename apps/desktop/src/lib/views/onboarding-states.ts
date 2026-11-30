// Named onboarding states: identity create/restore crossed with
// drive create/join.
//
// The human path has two independent decisions — create or restore
// the device identity, then create or join a drive — but they were
// exercised together in one acceptance leg, so a failure in one was
// hard to attribute. This module names the four combinations and
// gives each its own verification predicate over already-observed
// facts. The predicates decide from operation outcomes plus the
// paired observation, never from CLI text; a refused or uncertain
// outcome never implies a committed write.
//
// Pending reuse: a `permissionpending` provision result (exit 79, a
// macOS consent wait may be open) or an unenabled Finder domain
// surfaces as `pending`, never as a settled available state. The
// re-observation that already exists carries pending forward where
// it is wired — the backend's bounded re-observe window on pending
// socket outcomes, the completed-create registry re-read, the 5 s
// domain re-poll on the selected-drive workspace — and this status
// models the same rule for the combination: pending first, advance
// only on an answered owner. A transient `busy` is `failed` (retry,
// never assume), and an `unknown` domain is invisible here per the
// inert-unknown convention, so unknown-plus-complete reports
// `verified` exactly as the shell treats it elsewhere.
//
// Pure: no Tauri calls, no secrets, no clocks — every branch pins
// in `bun test` without mounting the app.

import type { DriveView, ProvisionReport } from "$lib/ipc/results.js";
import { shouldAdvanceAfterProvision } from "./format.js";

/** The identity decision: mint a fresh identity or adopt an existing one. */
export type IdentityPath = "create" | "restore";

/** The drive decision: start a fresh drive or join one by invitation. */
export type DrivePath = "create" | "join";

/** One of the four onboarding combinations. */
export interface OnboardingCombination {
  identity: IdentityPath;
  drive: DrivePath;
}

/** The four named combinations, each with its own verification below. */
export const ONBOARDING_COMBINATIONS: OnboardingCombination[] = [
  { identity: "create", drive: "create" },
  { identity: "create", drive: "join" },
  { identity: "restore", drive: "create" },
  { identity: "restore", drive: "join" },
];

/**
 * Write-down proof for identity create: the re-typed copy must match
 * the effective passphrase before anything commits. The stored copy
 * is the backup, so a mismatch means the backup is wrong — never
 * commit it. Mirrors the Finish gate in `OnboardingView.svelte`.
 */
export function writeDownProofOk(
  passphrase: string | null,
  confirm: string,
): boolean {
  return passphrase !== null && passphrase !== "" && confirm === passphrase;
}

/**
 * Restore-branch file gate: both existing files must be chosen
 * before the verify step runs. Nothing is written on this path —
 * verify-then-adopt only. Mirrors `goPassphrase` in
 * `OnboardingView.svelte`.
 */
export function restoreFilesChosen(
  identityFile: string,
  passphraseFile: string,
): boolean {
  return identityFile.trim() !== "" && passphraseFile.trim() !== "";
}

/**
 * Identity create verifies through the atomic backend commit
 * (write, verify, adopt in one call): `completed` means the pair is
 * written, readable, and recorded. Anything else leaves nothing
 * claimed — not even a partial write the backend rolled back.
 */
export function identityCreateVerified(
  report: { result: { result: string } },
): boolean {
  return report.result.result === "completed";
}

/**
 * Identity restore verifies through two completions — first the
 * verify of the picked files, then the adopt that records them.
 * The files are already in place, so verification is read-back
 * only; a refusal records nothing.
 */
export function identityRestoreVerified(
  verifyReport: { result: { result: string } },
  adoptReport: { result: { result: string } },
): boolean {
  return (
    verifyReport.result.result === "completed" &&
    adoptReport.result.result === "completed"
  );
}

/**
 * Drive completion verifies by observation for both paths: the CLI
 * reported no error and the post-run registry read names the drive
 * dir. The paths differ at submission, not at completion — join's
 * invitation file and expected pins are verified before submit
 * (form blockers, backend re-validation), so both verify the same
 * committed fact afterwards. The switch is exhaustive so a future
 * path that genuinely needs different verification becomes a
 * conscious edit here instead of silently inheriting this one. A
 * clean exit alone never advances, and a refused or uncertain
 * outcome never advances even where the observation still names
 * the drive.
 */
export function driveAdvanceVerified(
  path: DrivePath,
  report: ProvisionReport,
  driveDir: string,
): boolean {
  switch (path) {
    case "create":
    case "join":
      return shouldAdvanceAfterProvision(report, driveDir);
  }
}

/** A provision that ended in the consent-wait outcome. */
export function isPendingProvisionReport(report: ProvisionReport): boolean {
  return report.result.result === "permissionpending";
}

/** A drive whose Finder domain is not enabled yet. */
export function isDriveDomainPending(
  drive: Pick<DriveView, "finder_domain"> | null | undefined,
): boolean {
  return drive?.finder_domain.state === "pending";
}

/** Where one onboarding combination stands. */
export type CombinationStatus = "verified" | "pending" | "failed";

/**
 * Status of one identity+drive combination from already-observed
 * facts. Pending first: a consent wait or an unenabled domain is
 * visible as pending rather than a settled state, and the existing
 * re-observation carries it to verified without operator refresh.
 * Verified only where the identity path completed and the drive
 * completion is observation-confirmed; everything else failed —
 * never a committed write implied by a refusal.
 */
export function combinationStatus(
  combination: OnboardingCombination,
  identity: { verified: boolean },
  drive: {
    report: ProvisionReport;
    driveDir: string;
    view: Pick<DriveView, "finder_domain"> | null | undefined;
  },
): CombinationStatus {
  if (isPendingProvisionReport(drive.report) || isDriveDomainPending(drive.view)) {
    return "pending";
  }
  if (
    identity.verified &&
    driveAdvanceVerified(combination.drive, drive.report, drive.driveDir)
  ) {
    return "verified";
  }
  return "failed";
}
