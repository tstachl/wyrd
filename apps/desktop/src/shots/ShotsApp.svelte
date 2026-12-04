<!-- Local UI preview: the same components as the app, hand-written
fixture answers, served from the host. Mocked data only — nothing
here is an owner answer, and nothing here ships in the app bundle
(`dist-shots/` is a separate build the Tauri shell never serves).
Replaces the Tart Safari-preview legs: these states render on the
host in milliseconds instead of behind a VM boot. -->
<script lang="ts">
  import { Badge } from "$lib/components/ui/badge/index.js";
  import { Separator } from "$lib/components/ui/separator/index.js";
  import UnlockView from "$lib/views/UnlockView.svelte";
  import UnavailableView from "$lib/views/UnavailableView.svelte";
  import StatusView from "$lib/views/StatusView.svelte";
  import DevicesView from "$lib/views/DevicesView.svelte";
  import SettingsView from "$lib/views/SettingsView.svelte";
  import ProvisioningView from "$lib/views/ProvisioningView.svelte";
  import AdoptDriveView from "$lib/views/AdoptDriveView.svelte";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type {
    RecordedInvitation,
    Served,
    SparseUpdateArgs,
    WirePolicyStatus,
  } from "$lib/ipc/results.js";
  import {
    demoExternalDrive,
    demoKeys,
    demoOnboarding,
    demoReport,
    lockedSession,
    missingService,
    rosterInvited,
    rosterLarge,
    rosterOwner,
    rosterReader,
    rosterUnknown,
    settingsConfigured,
    statusDiverged,
    statusFirstRun,
    statusIncomplete,
    statusPaused,
    statusSyncing,
    stoppedService,
    storeCredentials,
  } from "./fixtures.js";

  const ok = <T>(value: T): Promise<IpcResult<T>> => Promise.resolve({ ok: true, value });
  const neverReport = () => Promise.resolve(null);
</script>

<div class="mx-auto flex min-h-screen w-full max-w-5xl flex-col gap-16 px-6 pt-8 pb-16 font-sans">
  <header class="flex flex-col gap-2">
    <div class="flex items-center gap-2">
      <h1 class="text-2xl font-semibold tracking-tight">Wyrd UI preview</h1>
      <Badge variant="secondary">Preview — mocked data, not a live drive</Badge>
    </div>
    <p class="text-sm text-muted-foreground">
      Same components as the app, fixture answers only. Served from the host with
      <span class="font-mono">bun run preview:shots</span>; never built into the app bundle,
      never asserted in CI (behavior tests own the pins).
    </p>
  </header>

  <section id="locked" aria-label="Locked drive" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Locked — session needs the passphrase</h2>
    <UnlockView
      driveLabel="/drives/alpha"
      driveName="alpha"
      detail={lockedSession.detail}
      pending={false}
      identityReady={true}
      credentialReference={storeCredentials}
      unlockError={null}
      onUnlock={async () => {}}
      onRefreshCredentials={() => {}}
    />
  </section>

  <Separator />

  <section id="unavailable-stopped" aria-label="Unavailable drive, stopped service" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Unavailable — installed but stopped</h2>
    <UnavailableView
      driveLabel="/drives/alpha"
      detail="no owner serves and no service definition exists"
      pending={false}
      onRetry={() => {}}
      serviceState={stoppedService}
      onStart={() => {}}
      diagnosticsSnapshot={null}
      finderIntegration={null}
      socketResolution={null}
      onRefreshDiagnostics={async () => null}
      onDiagnosticsSet={async () => ({ ok: true, value: "default" })}
      onExport={async () => ({ state: "failed", reason: "preview never exports" })}
    />
  </section>

  <Separator />

  <section id="unavailable-missing" aria-label="Unavailable drive, missing definition" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Unavailable — no service definition</h2>
    <UnavailableView
      driveLabel="/drives/alpha"
      detail={null}
      pending={false}
      onRetry={() => {}}
      serviceState={missingService}
      canReinstall={false}
      onReinstall={() => {}}
      onUnlock={() => {}}
      diagnosticsSnapshot={null}
      finderIntegration={null}
      socketResolution={null}
      onRefreshDiagnostics={async () => null}
      onDiagnosticsSet={async () => ({ ok: true, value: "default" })}
      onExport={async () => ({ state: "failed", reason: "preview never exports" })}
    />
  </section>

  <Separator />

  <section id="first-run" aria-label="Status, first run" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Status — first run</h2>
    <StatusView
      snapshot={{ data: statusFirstRun, observedAtMs: Date.now() }}
      roster={{ data: rosterOwner(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onAddDevice={() => {}}
      onPolicyStatus={() =>
        ok<Served<WirePolicyStatus>>([
          { files: [], conflicts: [], dirs: 0, symlinks_skipped: 0, complete: true },
          3,
          7,
        ])}
      onPause={() => ok(true)}
      onResume={() => ok(true)}
    />
  </section>

  <Separator />

  <section id="diverged" aria-label="Status, diverged" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Status — diverged branches</h2>
    <StatusView
      snapshot={{ data: statusDiverged, observedAtMs: Date.now() }}
      roster={{ data: rosterOwner(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onAddDevice={() => {}}
      onPolicyStatus={() =>
        ok<Served<WirePolicyStatus>>([
          {
            files: [{ path: "notes.txt", policy: "PINNED", presence: "PRESENT" }],
            conflicts: ["duel.txt"],
            dirs: 2,
            symlinks_skipped: 1,
            complete: false,
          },
          3,
          7,
        ])}
      onPause={() => ok(true)}
      onResume={() => ok(true)}
    />
  </section>

  <Separator />

  <section id="incomplete" aria-label="Status, incomplete" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Status — incomplete head picture</h2>
    <StatusView
      snapshot={{ data: statusIncomplete, observedAtMs: Date.now() }}
      roster={{ data: rosterOwner(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onAddDevice={() => {}}
      onPolicyStatus={() =>
        ok<Served<WirePolicyStatus>>([
          { files: [], conflicts: [], dirs: 0, symlinks_skipped: 0, complete: true },
          3,
          7,
        ])}
      onPause={() => ok(true)}
      onResume={() => ok(true)}
    />
  </section>

  <Separator />

  <section id="paused" aria-label="Status, paused" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Status — paused loop</h2>
    <StatusView
      snapshot={{ data: statusPaused, observedAtMs: Date.now() }}
      roster={{ data: rosterOwner(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onAddDevice={() => {}}
      onPolicyStatus={() =>
        ok<Served<WirePolicyStatus>>([
          { files: [], conflicts: [], dirs: 0, symlinks_skipped: 0, complete: true },
          3,
          7,
        ])}
      onPause={() => ok(true)}
      onResume={() => ok(true)}
    />
  </section>

  <Separator />

  <section id="syncing" aria-label="Status, syncing" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Status — waiting work in flight</h2>
    <StatusView
      snapshot={{ data: statusSyncing, observedAtMs: Date.now() }}
      roster={{ data: rosterOwner(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onAddDevice={() => {}}
      onPolicyStatus={() =>
        ok<Served<WirePolicyStatus>>([
          { files: [], conflicts: [], dirs: 0, symlinks_skipped: 0, complete: true },
          3,
          7,
        ])}
      onPause={() => ok(true)}
      onResume={() => ok(true)}
    />
  </section>

  <Separator />

  <section id="devices-owner" aria-label="Devices, owner roster" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Devices — owner roster with ledger join</h2>
    <DevicesView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: rosterOwner(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      credentialReference={storeCredentials}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onInvite={async () => demoReport()}
      onRecord={async () => ok<RecordedInvitation>([rosterOwner().entries[1]?.device_id ?? "b".repeat(64), 1700000001])}
      onReissue={async () => demoReport()}
      onDismiss={async () => ok(true)}
      onRemove={async () => demoReport()}
      onRotate={async () => demoReport()}
      onSetOwner={async () => demoReport()}
      onPairingExport={async () => demoReport()}
      onPairingMaterial={async () =>
        ok(`device ${"a".repeat(64)}\nencryption-key ${"c".repeat(64)}\n`)
      }
      onOpenSettings={() => {}}
    />
  </section>

  <Separator />

  <section id="devices-reader" aria-label="Devices, reader" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Devices — reader, no owner actions</h2>
    <DevicesView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: rosterReader(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      credentialReference={storeCredentials}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onInvite={async () => demoReport()}
      onRecord={async () => ok<RecordedInvitation>(["b".repeat(64), 1700000001])}
      onReissue={async () => demoReport()}
      onDismiss={async () => ok(true)}
      onRemove={async () => demoReport()}
      onRotate={async () => demoReport()}
      onSetOwner={async () => demoReport()}
      onPairingExport={async () => demoReport()}
      onPairingMaterial={async () =>
        ok(`device ${"a".repeat(64)}\nencryption-key ${"c".repeat(64)}\n`)
      }
      onOpenSettings={() => {}}
    />
  </section>

  <Separator />

  <section id="devices-invited" aria-label="Devices, invited row" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Devices — invited row with reissue and dismiss</h2>
    <DevicesView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: rosterInvited(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      credentialReference={storeCredentials}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onInvite={async () => demoReport()}
      onRecord={async () => ok<RecordedInvitation>(["b".repeat(64), 1700000001])}
      onReissue={async () => demoReport()}
      onDismiss={async () => ok(true)}
      onRemove={async () => demoReport()}
      onRotate={async () => demoReport()}
      onSetOwner={async () => demoReport()}
      onPairingExport={async () => demoReport()}
      onPairingMaterial={async () =>
        ok(`device ${"a".repeat(64)}\nencryption-key ${"c".repeat(64)}\n`)
      }
      onOpenSettings={() => {}}
    />
  </section>

  <Separator />

  <section id="devices-unknown" aria-label="Devices, unknown roster" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Devices — unknown roster, never an empty roster</h2>
    <DevicesView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: rosterUnknown(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      credentialReference={storeCredentials}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onInvite={async () => demoReport()}
      onRecord={async () => ok<RecordedInvitation>(["b".repeat(64), 1700000001])}
      onReissue={async () => demoReport()}
      onDismiss={async () => ok(true)}
      onRemove={async () => demoReport()}
      onRotate={async () => demoReport()}
      onSetOwner={async () => demoReport()}
      onPairingExport={async () => demoReport()}
      onPairingMaterial={async () =>
        ok(`device ${"a".repeat(64)}\nencryption-key ${"c".repeat(64)}\n`)
      }
      onOpenSettings={() => {}}
    />
  </section>

  <Separator />

  <section id="devices-large" aria-label="Devices, large roster" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Devices — twelve rows with a reader row and hostile labels</h2>
    <DevicesView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: rosterLarge(), observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      credentialReference={storeCredentials}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onInvite={async () => demoReport()}
      onRecord={async () => ok<RecordedInvitation>(["b".repeat(64), 1700000001])}
      onReissue={async () => demoReport()}
      onDismiss={async () => ok(true)}
      onRemove={async () => demoReport()}
      onRotate={async () => demoReport()}
      onSetOwner={async () => demoReport()}
      onPairingExport={async () => demoReport()}
      onPairingMaterial={async () =>
        ok(`device ${"a".repeat(64)}\nencryption-key ${"c".repeat(64)}\n`)
      }
      onOpenSettings={() => {}}
    />
  </section>

  <Separator />

  <section id="settings-reading" aria-label="Settings, reading" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Settings — reading limits</h2>
    <SettingsView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={null}
      credentialReference={storeCredentials}
      pending={true}
      transportNotice={null}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onLeave={neverReport}
      onDelete={neverReport}
      onDriveExport={neverReport}
      onApply={async (_update: SparseUpdateArgs) => ({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      })}
      session={{ state: "unlocked", detail: "open" }}
      onRestartService={async () => null}
      onRefreshDrives={() => {}}
    />
  </section>

  <Separator />

  <section id="storage" aria-label="Settings, unread" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Settings — couldn't read (with Try again)</h2>
    <SettingsView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={null}
      credentialReference={storeCredentials}
      pending={false}
      transportNotice={null}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onLeave={neverReport}
      onDelete={neverReport}
      onDriveExport={neverReport}
      onApply={async (_update: SparseUpdateArgs) => ({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      })}
      session={{ state: "unlocked", detail: "open" }}
      onRestartService={async () => null}
      onRefreshDrives={() => {}}
    />
  </section>

  <Separator />

  <section id="settings-loaded" aria-label="Settings, loaded limits" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Settings — loaded limits with More limits</h2>
    <SettingsView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: settingsConfigured(), observedAtMs: Date.now() }}
      credentialReference={storeCredentials}
      pending={false}
      transportNotice={null}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onLeave={neverReport}
      onDelete={neverReport}
      onDriveExport={neverReport}
      onApply={async (_update: SparseUpdateArgs) => ({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      })}
      session={{ state: "unlocked", detail: "open" }}
      onRestartService={async () => null}
      onRefreshDrives={() => {}}
    />
  </section>

  <Separator />

  <section id="settings-identity" aria-label="Settings, device identity" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Settings — device identity repair section</h2>
    <SettingsView
      driveDir="/drives/alpha"
      driveName="alpha"
      snapshot={{ data: settingsConfigured(), observedAtMs: Date.now() }}
      credentialReference={storeCredentials}
      pending={false}
      transportNotice={null}
      identityFile={null}
      passphraseFile={null}
      onRefresh={() => {}}
      onLeave={neverReport}
      onDelete={neverReport}
      onDriveExport={neverReport}
      onApply={async (_update: SparseUpdateArgs) => ({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      })}
      session={{ state: "unlocked", detail: "open" }}
      onRestartService={async () => null}
      onRefreshDrives={() => {}}
      identityDefaults={demoKeys}
      identityDetail="The last identity check completed without finding a problem."
      onIdentityVerify={async () => demoOnboarding()}
      onIdentityAdopt={async () => demoOnboarding()}
      onIdentityAdopted={() => {}}
      onIdentityCreateNew={() => {}}
    />
  </section>

  <Separator />

  <section id="add-drive-first-run" aria-label="Add drive, first run" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Add drive — first run, identity step above the decision</h2>
    <ProvisioningView
      pending={false}
      initialIdentityFile={null}
      initialPassphraseFile={null}
      initialMode="create"
      identityStep={{
        defaults: demoKeys,
        verified: null,
        fixMode: false,
        onNewPassphrase: async () => demoOnboarding("correct horse battery staple"),
        onCommit: async () => demoOnboarding(),
        onVerify: async () => demoOnboarding(),
        onAdopt: async () => demoOnboarding(),
        onReveal: async () => true,
        onIdentityReady: () => {},
        onCreateNew: () => {},
      }}
      onCreate={neverReport}
      onJoin={neverReport}
      onDone={() => {}}
      onBack={null}
    />
  </section>

  <Separator />

  <section id="add-drive-fix" aria-label="Add drive, fix half-present identity" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Add drive — half-present identity, adopt or start over</h2>
    <ProvisioningView
      pending={false}
      initialIdentityFile={null}
      initialPassphraseFile={null}
      initialMode="create"
      identityStep={{
        defaults: { ...demoKeys, identity_exists: true },
        verified: null,
        fixMode: true,
        onNewPassphrase: async () => demoOnboarding(),
        onCommit: async () => demoOnboarding(),
        onVerify: async () => demoOnboarding(),
        onAdopt: async () => demoOnboarding(),
        onReveal: async () => true,
        onIdentityReady: () => {},
        onCreateNew: () => {},
      }}
      onCreate={neverReport}
      onJoin={neverReport}
      onDone={() => {}}
      onBack={null}
    />
  </section>

  <Separator />

  <section id="adopt-drive" aria-label="Adopt external drive" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Adopt — drive found outside the shell</h2>
    <AdoptDriveView
      defaults={demoKeys}
      externalDrive={demoExternalDrive}
      pending={false}
      onVerify={async () => demoOnboarding()}
      onAdopt={async () => demoOnboarding()}
      onDone={() => {}}
    />
  </section>
</div>
