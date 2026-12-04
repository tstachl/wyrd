// Pure argument builders for the constrained CLI adapter surface
// (`./operations.ts`, backend `crates/wyrd-desktop/src/commands.rs`).
// Views call these so the store-reference shapes pin here instead of
// only in copy: store mode names `credentialBackend: "os-store"` plus
// the derived account (seeds ride beside it for a fresh bootstrap,
// never for leave), file mode carries the picked paths and no backend
// keys. References only, never secrets.
//
// Run: `bun run test` from `apps/desktop/`.

import type {
  DriveExportArgs,
  MemberReadView,
  PairingExportArgs,
  PairingMaterialArgs,
  ProvisionCreateArgs,
  ProvisionDeleteArgs,
  ProvisionInviteArgs,
  ProvisionJoinArgs,
  ProvisionLeaveArgs,
  ProvisionMemberReadArgs,
  ProvisionReconfigureArgs,
  ProvisionReissueArgs,
  ProvisionRemoveArgs,
  ProvisionRotateArgs,
  ProvisionSetOwnerArgs,
  SharingCredentials,
} from "./operations.js";

export type CredentialMode = "store" | "file";

/**
 * One create payload: store mode names the derived account with the
 * seeds beside it (the CLI's one-time bootstrap inputs); file mode
 * carries the picked paths and no backend keys.
 */
export function buildCreateArgs(input: {
  name: string;
  driveDir: string;
  relays: string[];
  credentialMode: CredentialMode;
  storeAccount: string;
  seedIdentityFile: string;
  seedPassphraseFile: string;
  fileIdentityFile: string;
  filePassphraseFile: string;
}): ProvisionCreateArgs {
  if (input.credentialMode === "store") {
    return {
      name: input.name,
      driveDir: input.driveDir,
      relays: input.relays,
      identityFile: input.seedIdentityFile,
      passphraseFile: input.seedPassphraseFile,
      credentialBackend: "os-store",
      credentialAccount: input.storeAccount,
      mode: "vault",
      noService: false,
    };
  }
  return {
    name: input.name,
    driveDir: input.driveDir,
    relays: input.relays,
    identityFile: input.fileIdentityFile,
    passphraseFile: input.filePassphraseFile,
    mode: "vault",
    noService: false,
  };
}

/** One join payload: as create, plus the sealed invitation file and
 * the optional out-of-band expectation pins (absent or blank pins
 * are not sent, so the backend leaves those fields unchecked). */
export function buildJoinArgs(
  input: Parameters<typeof buildCreateArgs>[0] & {
    invitationFile: string;
    expectedOwner?: string;
    expectedDrive?: string;
    expectedGenesis?: string;
  },
): ProvisionJoinArgs {
  const { invitationFile, expectedOwner, expectedDrive, expectedGenesis, ...rest } = input;
  const trimmed = {
    expectedOwner: expectedOwner?.trim() || undefined,
    expectedDrive: expectedDrive?.trim() || undefined,
    expectedGenesis: expectedGenesis?.trim() || undefined,
  };
  return {
    ...buildCreateArgs(rest),
    invitationFile,
    ...(trimmed.expectedOwner ? { expectedOwner: trimmed.expectedOwner } : {}),
    ...(trimmed.expectedDrive ? { expectedDrive: trimmed.expectedDrive } : {}),
    ...(trimmed.expectedGenesis ? { expectedGenesis: trimmed.expectedGenesis } : {}),
  };
}

/**
 * One reconfigure payload: empty relays keep the registered set,
 * mode and mountpoint ride from the registry observation. Store mode
 * names the derived reference (reads the provisioned item, never
 * seeds); file mode carries the verified pair. The file branch
 * refuses before any spawn where the pair is absent — mirrored by
 * the caller's gate.
 */
export function buildReconfigureArgs(input: {
  driveDir: string;
  relays: string[];
  credentialMode: CredentialMode;
  storeAccount: string;
  identityFile: string | null;
  passphraseFile: string | null;
  mode: string;
  mountpoint: string | undefined;
  noService: boolean;
}): ProvisionReconfigureArgs | null {
  if (input.credentialMode === "store") {
    return {
      driveDir: input.driveDir,
      relays: input.relays,
      credentialBackend: "os-store",
      credentialAccount: input.storeAccount,
      mode: input.mode,
      mountpoint: input.mountpoint,
      noService: input.noService,
    };
  }
  if (input.identityFile === null || input.passphraseFile === null) return null;
  return {
    driveDir: input.driveDir,
    relays: input.relays,
    identityFile: input.identityFile,
    passphraseFile: input.passphraseFile,
    mode: input.mode,
    mountpoint: input.mountpoint,
    noService: input.noService,
  };
}

/**
 * One leave payload: store mode names only the derived account (the
 * provisioned item, never seeds); file mode carries the verified
 * pair.
 */
export function buildLeaveArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  acknowledged: boolean;
}): ProvisionLeaveArgs {
  if (input.credentialMode === "store" && input.storeAccount !== null) {
    return {
      driveDir: input.driveDir,
      credentialBackend: "os-store",
      credentialAccount: input.storeAccount,
      acknowledged: input.acknowledged,
    };
  }
  return {
    driveDir: input.driveDir,
    identityFile: input.identityFile ?? undefined,
    passphraseFile: input.passphraseFile ?? undefined,
    acknowledged: input.acknowledged,
  };
}

/**
 * One local-data removal payload: the same credential reference
 * shape as leave, with its own terminal acknowledgement. No seed is
 * ever sent — the CLI reads the provisioned credential.
 */
export function buildDeleteArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  acknowledged: boolean;
}): ProvisionDeleteArgs {
  if (input.credentialMode === "store" && input.storeAccount !== null) {
    return {
      driveDir: input.driveDir,
      credentialBackend: "os-store",
      credentialAccount: input.storeAccount,
      acknowledged: input.acknowledged,
    };
  }
  return {
    driveDir: input.driveDir,
    identityFile: input.identityFile ?? undefined,
    passphraseFile: input.passphraseFile ?? undefined,
    acknowledged: input.acknowledged,
  };
}

/**
 * One pairing-material public value: 64 hex characters (a device id
 * or a registered encryption key). Fast feedback only — the backend
 * and the CLI enforce it again before anything is admitted.
 */
export function isPairingHex(value: string): boolean {
  return value.length === 64 && /^[0-9a-fA-F]+$/.test(value);
}

function sharingCredentials(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
}): SharingCredentials {
  if (input.credentialMode === "store" && input.storeAccount !== null) {
    return {
      driveDir: input.driveDir,
      credentialBackend: "os-store",
      credentialAccount: input.storeAccount,
    };
  }
  return {
    driveDir: input.driveDir,
    identityFile: input.identityFile ?? undefined,
    passphraseFile: input.passphraseFile ?? undefined,
  };
}

/**
 * One invite payload: the pairing material's public lines plus the
 * invitation destination and the reader toggle. Store mode names
 * only the derived account (the provisioned item, never seeds);
 * file mode carries the verified pair.
 */
export function buildInviteArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  device: string;
  encryptionKey: string;
  out: string;
  reader: boolean;
}): ProvisionInviteArgs {
  return {
    ...sharingCredentials(input),
    device: input.device.trim(),
    encryptionKey: input.encryptionKey.trim(),
    out: input.out,
    reader: input.reader,
  };
}

/**
 * One reissue payload: the device plus the invitation destination.
 * Same credential reference shape as invite; authors nothing new.
 */
export function buildReissueArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  device: string;
  out: string;
}): ProvisionReissueArgs {
  return {
    ...sharingCredentials(input),
    device: input.device.trim(),
    out: input.out,
  };
}

/**
 * One pairing-export payload: only the credential reference and the
 * material destination. The file holds two public lines and travels
 * out-of-band to the owner.
 */
export function buildPairingExportArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  out: string;
}): PairingExportArgs {
  return {
    ...sharingCredentials(input),
    out: input.out,
  };
}

/**
 * One pairing-display payload: only the credential reference. No
 * destination — the CLI prints the material to stdout instead of a
 * file, and the adapter returns the text for display or copy.
 */
export function buildPairingMaterialArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
}): PairingMaterialArgs {
  return sharingCredentials(input);
}

/**
 * One drive-export payload: only the credential reference and the
 * destination directory. The destination must not exist or must be
 * empty — a populated tree refuses before any process spawns, so
 * no run ever merges into another tree. Store mode names only the
 * derived account (the provisioned item, never seeds); file mode
 * carries the verified pair.
 */
export function buildDriveExportArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  out: string;
}): DriveExportArgs {
  return {
    ...sharingCredentials(input),
    out: input.out,
  };
}

/**
 * One removal payload: the device plus the last-owner
 * acknowledgement. `acknowledged` is true only where the person
 * checked the terminal consequence in the dialog — the CLI refuses
 * a last-owner removal without `--yes`, and the dialog cannot be
 * bypassed from here.
 */
export function buildRemoveArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  device: string;
  acknowledged: boolean;
}): ProvisionRemoveArgs {
  return {
    ...sharingCredentials(input),
    device: input.device.trim(),
    acknowledged: input.acknowledged,
  };
}

/**
 * One rotation payload: only the credential reference. Membership
 * unchanged — only the epoch secret turns over.
 */
export function buildRotateArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
}): ProvisionRotateArgs {
  return sharingCredentials(input);
}

/**
 * One handover payload: the incoming owner plus the credential
 * reference. Authority comes from the pre-transition owner set, so
 * the dialog states the outgoing-owner consequence before asking.
 */
export function buildSetOwnerArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  device: string;
}): ProvisionSetOwnerArgs {
  return {
    ...sharingCredentials(input),
    device: input.device.trim(),
  };
}

/**
 * One membership-read payload: the credential reference plus which
 * offline projection to read. Authors nothing; the report renders
 * verbatim and is never parsed.
 */
export function buildMemberReadArgs(input: {
  driveDir: string;
  credentialMode: CredentialMode;
  storeAccount: string | null;
  identityFile: string | null;
  passphraseFile: string | null;
  view: MemberReadView;
}): ProvisionMemberReadArgs {
  return {
    ...sharingCredentials(input),
    view: input.view,
  };
}
