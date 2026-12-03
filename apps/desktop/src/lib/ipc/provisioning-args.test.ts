// Behavior pins for the provisioning argument builders
// (`./provisioning-args.ts`). Copy pins cover the toggle wording;
// these pin the actual IPC payloads the flip submits: store mode
// names `credentialBackend: "os-store"` plus the derived account
// (seeds beside a fresh bootstrap, never beside leave), file mode
// carries the picked paths and no backend keys.
//
// Run: `bun run test` from `apps/desktop/`.

import { expect, test } from "bun:test";
import { buildCreateArgs, buildDeleteArgs, buildDriveExportArgs, buildInviteArgs, buildJoinArgs, buildLeaveArgs, buildMemberReadArgs, buildPairingExportArgs, buildReconfigureArgs, buildReissueArgs, buildRemoveArgs, buildRotateArgs, buildSetOwnerArgs, isPairingHex } from "./provisioning-args.js";

test("store create seeds the item and names the reference", () => {
  expect(
    buildCreateArgs({
      name: "alpha",
      driveDir: "/drives/alpha",
      relays: ["wss://relay.example"],
      credentialMode: "store",
      storeAccount: "wyrd-drive-alpha",
      seedIdentityFile: "/keys/identity",
      seedPassphraseFile: "/keys/passphrase",
      fileIdentityFile: "/operator/identity",
      filePassphraseFile: "/operator/passphrase",
    }),
  ).toEqual({
    name: "alpha",
    driveDir: "/drives/alpha",
    relays: ["wss://relay.example"],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    mode: "vault",
    noService: false,
  });
});

test("file create carries the picked paths and no backend keys", () => {
  expect(
    buildCreateArgs({
      name: "alpha",
      driveDir: "/drives/alpha",
      relays: ["wss://relay.example"],
      credentialMode: "file",
      storeAccount: "wyrd-drive-alpha",
      seedIdentityFile: "/keys/identity",
      seedPassphraseFile: "/keys/passphrase",
      fileIdentityFile: "/operator/identity",
      filePassphraseFile: "/operator/passphrase",
    }),
  ).toEqual({
    name: "alpha",
    driveDir: "/drives/alpha",
    relays: ["wss://relay.example"],
    identityFile: "/operator/identity",
    passphraseFile: "/operator/passphrase",
    mode: "vault",
    noService: false,
  });
});

test("store join adds the invitation beside the seeds and reference", () => {
  expect(
    buildJoinArgs({
      name: "beta",
      driveDir: "/drives/beta",
      relays: [],
      credentialMode: "store",
      storeAccount: "wyrd-drive-beta",
      seedIdentityFile: "/keys/identity",
      seedPassphraseFile: "/keys/passphrase",
      fileIdentityFile: "/operator/identity",
      filePassphraseFile: "/operator/passphrase",
      invitationFile: "/tmp/invite.sealed",
    }),
  ).toEqual({
    name: "beta",
    driveDir: "/drives/beta",
    relays: [],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-beta",
    invitationFile: "/tmp/invite.sealed",
    mode: "vault",
    noService: false,
  });
});

test("join forwards trimmed expectation pins, omitting blank ones", () => {
  expect(
    buildJoinArgs({
      name: "beta",
      driveDir: "/drives/beta",
      relays: [],
      credentialMode: "store",
      storeAccount: "wyrd-drive-beta",
      seedIdentityFile: "/keys/identity",
      seedPassphraseFile: "/keys/passphrase",
      fileIdentityFile: "/operator/identity",
      filePassphraseFile: "/operator/passphrase",
      invitationFile: "/tmp/invite.sealed",
      expectedOwner: `  ${"a".repeat(64)}  `,
      expectedDrive: "",
      expectedGenesis: "   ",
    }),
  ).toEqual({
    name: "beta",
    driveDir: "/drives/beta",
    relays: [],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-beta",
    invitationFile: "/tmp/invite.sealed",
    expectedOwner: "a".repeat(64),
    mode: "vault",
    noService: false,
  });
});

test("store leave names only the item, never seeds", () => {
  expect(
    buildLeaveArgs({
      driveDir: "/drives/alpha",
      credentialMode: "store",
      storeAccount: "wyrd-drive-alpha",
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      acknowledged: true,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    acknowledged: true,
  });
});

test("file leave carries the verified pair and no backend keys", () => {
  expect(
    buildLeaveArgs({
      driveDir: "/drives/alpha",
      credentialMode: "file",
      storeAccount: "wyrd-drive-alpha",
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      acknowledged: true,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    acknowledged: true,
  });
});

test("store reconfigure names the reference and keeps supervision", () => {
  expect(
    buildReconfigureArgs({
      driveDir: "/drives/alpha",
      relays: [],
      credentialMode: "store",
      storeAccount: "wyrd-drive-alpha",
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      mode: "vault",
      mountpoint: undefined,
      noService: false,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    relays: [],
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    mode: "vault",
    mountpoint: undefined,
    noService: false,
  });
});

test("file reconfigure carries the verified pair and no backend keys", () => {
  expect(
    buildReconfigureArgs({
      driveDir: "/drives/alpha",
      relays: [],
      credentialMode: "file",
      storeAccount: "wyrd-drive-alpha",
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      mode: "vault",
      mountpoint: undefined,
      noService: false,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    relays: [],
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    mode: "vault",
    mountpoint: undefined,
    noService: false,
  });
});

test("file reconfigure refuses before any spawn where the pair is absent", () => {
  expect(
    buildReconfigureArgs({
      driveDir: "/drives/alpha",
      relays: [],
      credentialMode: "file",
      storeAccount: "wyrd-drive-alpha",
      identityFile: null,
      passphraseFile: "/keys/passphrase",
      mode: "vault",
      mountpoint: undefined,
      noService: false,
    }),
  ).toBeNull();
});

test("local removal names only the provisioned credential reference", () => {
  expect(
    buildDeleteArgs({
      driveDir: "/drives/alpha",
      credentialMode: "store",
      storeAccount: "wyrd-drive-alpha",
      identityFile: null,
      passphraseFile: null,
      acknowledged: true,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    acknowledged: true,
  });
  expect(
    buildDeleteArgs({
      driveDir: "/drives/alpha",
      credentialMode: "file",
      storeAccount: "wyrd-drive-alpha",
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      acknowledged: false,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    acknowledged: false,
  });
});

test("pairing hex accepts 64 hex and refuses the obvious miss", () => {
  expect(isPairingHex("a".repeat(64))).toBe(true);
  expect(isPairingHex("A".repeat(64))).toBe(true);
  expect(isPairingHex("abc")).toBe(false);
  expect(isPairingHex("z".repeat(64))).toBe(false);
  expect(isPairingHex("")).toBe(false);
});

test("store invite names the item plus device, key, destination and role", () => {
  expect(
    buildInviteArgs({
      driveDir: "/drives/alpha",
      credentialMode: "store",
      storeAccount: "wyrd-drive-alpha",
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      device: `  ${"a".repeat(64)}  `,
      encryptionKey: "b".repeat(64),
      out: "/tmp/invite.sealed",
      reader: true,
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    device: "a".repeat(64),
    encryptionKey: "b".repeat(64),
    out: "/tmp/invite.sealed",
    reader: true,
  });
});

test("file invite carries the pair and no backend keys", () => {
  const built = buildInviteArgs({
    driveDir: "/drives/alpha",
    credentialMode: "file",
    storeAccount: "wyrd-drive-alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    device: "a".repeat(64),
    encryptionKey: "b".repeat(64),
    out: "/tmp/invite.sealed",
    reader: false,
  });
  expect(built.credentialBackend).toBeUndefined();
  expect(built.identityFile).toBe("/keys/identity");
  expect(built.reader).toBe(false);
});

test("reissue and pairing export share the credential shape, minus admission fields", () => {
  const base = {
    driveDir: "/drives/alpha",
    credentialMode: "store" as const,
    storeAccount: "wyrd-drive-alpha",
    identityFile: null,
    passphraseFile: null,
  };
  expect(buildReissueArgs({ ...base, device: "a".repeat(64), out: "/tmp/r.sealed" })).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    device: "a".repeat(64),
    out: "/tmp/r.sealed",
  });
  expect(buildPairingExportArgs({ ...base, out: "/tmp/pairing.txt" })).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    out: "/tmp/pairing.txt",
  });
});

test("remove, rotate, handover and read share the credential shape", () => {
  const base = {
    driveDir: "/drives/alpha",
    credentialMode: "store" as const,
    storeAccount: "wyrd-drive-alpha",
    identityFile: null,
    passphraseFile: null,
  };
  expect(
    buildRemoveArgs({ ...base, device: `  ${"a".repeat(64)}  `, acknowledged: true }),
  ).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    device: "a".repeat(64),
    acknowledged: true,
  });
  expect(buildRotateArgs(base)).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
  });
  expect(buildSetOwnerArgs({ ...base, device: "c".repeat(64) })).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    device: "c".repeat(64),
  });
  expect(buildMemberReadArgs({ ...base, view: "log" })).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    view: "log",
  });
});

test("drive export carries only the credential reference and the destination", () => {
  const base = {
    driveDir: "/drives/alpha",
    credentialMode: "store" as const,
    storeAccount: "wyrd-drive-alpha",
    identityFile: null,
    passphraseFile: null,
  };
  expect(buildDriveExportArgs({ ...base, out: "/tmp/plain-tree" })).toEqual({
    driveDir: "/drives/alpha",
    credentialBackend: "os-store",
    credentialAccount: "wyrd-drive-alpha",
    out: "/tmp/plain-tree",
  });
  expect(
    buildDriveExportArgs({
      driveDir: "/drives/alpha",
      credentialMode: "file",
      storeAccount: null,
      identityFile: "/keys/identity",
      passphraseFile: "/keys/passphrase",
      out: "/tmp/plain-tree",
    }),
  ).toEqual({
    driveDir: "/drives/alpha",
    identityFile: "/keys/identity",
    passphraseFile: "/keys/passphrase",
    out: "/tmp/plain-tree",
  });
});
