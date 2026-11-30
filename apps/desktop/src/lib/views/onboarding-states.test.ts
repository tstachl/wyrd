// Pins for the four named onboarding combinations
// (`./onboarding-states.ts`): identity create/restore crossed with
// drive create/join. Each combination reaches its own verified
// terminal state from already-observed facts; a consent wait or an
// unenabled Finder domain surfaces as pending rather than settled;
// a refused or uncertain outcome never implies a committed write.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";
import type { ProvisionReport } from "$lib/ipc/results.js";
import {
  combinationStatus,
  driveAdvanceVerified,
  identityCreateVerified,
  identityRestoreVerified,
  isDriveDomainPending,
  isPendingProvisionReport,
  ONBOARDING_COMBINATIONS,
  restoreFilesChosen,
  writeDownProofOk,
  type DrivePath,
  type IdentityPath,
} from "./onboarding-states.js";

function report(
  result: ProvisionReport["result"],
  drives: string[] = ["/drives/alpha"],
): ProvisionReport {
  return {
    result,
    observed: {
      status: "ready",
      drives: drives.map((drive_dir) => ({
        name: "alpha",
        drive_dir,
        relays: [],
        service: "up",
        mode: "vault",
        mountpoint: null,
        availability: { state: "available" as const },
        service_state: { state: "running" as const, detail: "" },
        enablement: { enablement: "enabled" as const, detail: "" },
        finder_domain: {
          state: "ready" as const,
          detail: "",
          url: null,
          name: "alpha",
        },
        session: null,
      })),
      skipped: [],
    },
    membership: { epoch: 3, known_members: 1 },
  };
}

const completed = (drives?: string[]): ProvisionReport =>
  report({ result: "completed", detail: "ok" }, drives);
const pendingConsent = (): ProvisionReport =>
  report({
    result: "permissionpending",
    detail: "Waiting on the owner socket (exit 79)",
  });
const refused = (): ProvisionReport =>
  report({ result: "expectedfailure", detail: "no" });
const uncertain = (): ProvisionReport =>
  report({ result: "unknown", detail: "lost" });

const readyDomain = {
  state: "ready" as const,
  detail: "",
  url: null,
  name: "alpha",
};
const pendingDomain = {
  state: "pending" as const,
  detail: "Finder has not enabled this drive yet",
  url: null,
  name: "alpha",
};

test("the four combinations are named and distinct", () => {
  expect(ONBOARDING_COMBINATIONS).toHaveLength(4);
  const names = ONBOARDING_COMBINATIONS.map(
    (combo) => `${combo.identity}+${combo.drive}`,
  );
  expect(new Set(names).size).toBe(4);
  for (const identity of ["create", "restore"] as IdentityPath[]) {
    for (const drive of ["create", "join"] as DrivePath[]) {
      expect(names).toContain(`${identity}+${drive}`);
    }
  }
});

test("identity create verifies on the atomic commit, restore on verify plus adopt", () => {
  expect(
    identityCreateVerified({ result: { result: "completed" } }),
  ).toBe(true);
  expect(
    identityCreateVerified({ result: { result: "expectedfailure" } }),
  ).toBe(false);
  expect(
    identityRestoreVerified(
      { result: { result: "completed" } },
      { result: { result: "completed" } },
    ),
  ).toBe(true);
  // One half missing: nothing is adopted, so nothing verifies.
  expect(
    identityRestoreVerified(
      { result: { result: "completed" } },
      { result: { result: "expectedfailure" } },
    ),
  ).toBe(false);
  expect(
    identityRestoreVerified(
      { result: { result: "unknown" } },
      { result: { result: "completed" } },
    ),
  ).toBe(false);
});

test("write-down proof gates the create commit, file choice gates restore verify", () => {
  expect(writeDownProofOk("correct horse battery staple", "correct horse battery staple")).toBe(true);
  expect(writeDownProofOk("correct horse battery staple", "correct horse battery stapel")).toBe(false);
  expect(writeDownProofOk("", "")).toBe(false);
  expect(writeDownProofOk(null, "")).toBe(false);
  expect(restoreFilesChosen("/k/identity", "/k/passphrase")).toBe(true);
  expect(restoreFilesChosen("  ", "/k/passphrase")).toBe(false);
  expect(restoreFilesChosen("/k/identity", "")).toBe(false);
});

test("drive create and join verify by the same observation", () => {
  for (const path of ["create", "join"] as DrivePath[]) {
    expect(driveAdvanceVerified(path, completed(), "/drives/alpha")).toBe(true);
    // A clean exit where the registry does not name the drive
    // never advances — the registry has the last word.
    expect(driveAdvanceVerified(path, completed([]), "/drives/alpha")).toBe(false);
    // A refused or uncertain outcome never advances even where the
    // observation still names the drive: the reason stays on the form.
    expect(driveAdvanceVerified(path, refused(), "/drives/alpha")).toBe(false);
    expect(driveAdvanceVerified(path, uncertain(), "/drives/alpha")).toBe(false);
  }
});

test("each combination verifies where its identity and drive both verify", () => {
  for (const combo of ONBOARDING_COMBINATIONS) {
    expect(
      combinationStatus(
        combo,
        { verified: true },
        {
          report: completed(),
          driveDir: "/drives/alpha",
          view: { finder_domain: readyDomain },
        },
      ),
      `${combo.identity}+${combo.drive} verifies`,
    ).toBe("verified");
  }
});

test("a consent wait surfaces as pending, never settled, on every combination", () => {
  for (const combo of ONBOARDING_COMBINATIONS) {
    expect(
      combinationStatus(
        combo,
        { verified: true },
        {
          report: pendingConsent(),
          driveDir: "/drives/alpha",
          view: { finder_domain: readyDomain },
        },
      ),
      `${combo.identity}+${combo.drive} stays pending on a consent wait`,
    ).toBe("pending");
  }
  expect(isPendingProvisionReport(pendingConsent())).toBe(true);
  expect(isPendingProvisionReport(completed())).toBe(false);
});

test("an unenabled Finder domain surfaces as pending, never settled", () => {
  for (const combo of ONBOARDING_COMBINATIONS) {
    expect(
      combinationStatus(
        combo,
        { verified: true },
        {
          report: completed(),
          driveDir: "/drives/alpha",
          view: { finder_domain: pendingDomain },
        },
      ),
      `${combo.identity}+${combo.drive} stays pending on an unenabled domain`,
    ).toBe("pending");
  }
  expect(isDriveDomainPending({ finder_domain: pendingDomain })).toBe(true);
  expect(isDriveDomainPending({ finder_domain: readyDomain })).toBe(false);
  expect(isDriveDomainPending(null)).toBe(false);
});

test("a refused or uncertain outcome fails every combination, never implying a write", () => {
  for (const combo of ONBOARDING_COMBINATIONS) {
    for (const bad of [refused(), uncertain()] as ProvisionReport[]) {
      expect(
        combinationStatus(
          combo,
          { verified: true },
          {
            report: bad,
            driveDir: "/drives/alpha",
            view: { finder_domain: readyDomain },
          },
        ),
        `${combo.identity}+${combo.drive} fails on ${bad.result.result}`,
      ).toBe("failed");
    }
    // An unverified identity fails the combination even where the
    // drive observation is complete.
    expect(
      combinationStatus(
        combo,
        { verified: false },
        {
          report: completed(),
          driveDir: "/drives/alpha",
          view: { finder_domain: readyDomain },
        },
      ),
    ).toBe("failed");
  }
});
