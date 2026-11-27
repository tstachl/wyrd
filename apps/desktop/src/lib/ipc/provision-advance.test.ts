import { describe, expect, test } from "bun:test";
import type { DriveView, ProvisionReport, RegistryState } from "./results.js";
import {
  CREATE_REREAD_ATTEMPTS,
  CREATE_REREAD_DELAY_MS,
  observeAfterCreate,
} from "./provision-advance.js";

const beta = { name: "beta", drive_dir: "/drives/beta" } as DriveView;
const completed: ProvisionReport = {
  result: { result: "completed", detail: "wrote" },
  observed: { status: "nofile", drives: [], skipped: [] },
  membership: null,
};
const ready: RegistryState = { status: "ready", drives: [beta], skipped: [] };
const noDelay = async () => {};

describe("observeAfterCreate", () => {
  test("a completed create re-reads until the registry names the drive", async () => {
    const reads = [noFile(), Promise.resolve(ready), noFile()];
    const report = await observeAfterCreate(completed, "/drives/beta", () => reads.shift()!, noDelay);
    expect(report.observed).toEqual(ready);
    expect(reads.length).toBe(1);
  });

  test("stops after the bounded attempts when the write is still invisible", async () => {
    let reads = 0;
    const delays: number[] = [];
    const report = await observeAfterCreate(
      completed,
      "/drives/beta",
      async () => {
        reads += 1;
        return noFile();
      },
      async (ms) => {
        delays.push(ms);
      },
    );
    expect(reads).toBe(CREATE_REREAD_ATTEMPTS);
    expect(delays).toEqual(Array(CREATE_REREAD_ATTEMPTS - 1).fill(CREATE_REREAD_DELAY_MS));
    expect(report.observed.status).toBe("nofile");
  });

  test("a failed re-read keeps the last report", async () => {
    const report = await observeAfterCreate(
      completed,
      "/drives/beta",
      async () => {
        throw new Error("transport down");
      },
      noDelay,
    );
    expect(report).toEqual(completed);
  });

  test("a refused outcome is never re-read", async () => {
    let reads = 0;
    const refused: ProvisionReport = {
      ...completed,
      result: { result: "expectedfailure", detail: "refused" },
    };
    const report = await observeAfterCreate(
      refused,
      "/drives/beta",
      async () => {
        reads += 1;
        return ready;
      },
      noDelay,
    );
    expect(reads).toBe(0);
    expect(report).toEqual(refused);
  });
});

function noFile(): Promise<RegistryState> {
  return Promise.resolve({ status: "nofile", drives: [], skipped: [] });
}
