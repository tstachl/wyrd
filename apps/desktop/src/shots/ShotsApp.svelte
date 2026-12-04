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
  import SettingsView from "$lib/views/SettingsView.svelte";
  import type { IpcResult } from "$lib/ipc/types.js";
  import type { PolicyCounts } from "$lib/ipc/operations.js";
  import type {
    Served,
    SparseUpdateArgs,
    WirePolicyStatus,
  } from "$lib/ipc/results.js";
  import {
    demoReport,
    lockedSession,
    missingService,
    statusDiverged,
    statusFirstRun,
    statusIncomplete,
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

  <section aria-label="Locked drive" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Locked — session needs the passphrase</h2>
    <UnlockView
      driveLabel="/drives/alpha"
      driveName="alpha"
      detail={lockedSession.detail}
      pending={false}
      identityReady={true}
      unlockError={null}
      onUnlock={async () => {}}
    />
  </section>

  <Separator />

  <section aria-label="Unavailable drive, stopped service" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Unavailable — installed but stopped</h2>
    <UnavailableView
      driveLabel="/drives/alpha"
      detail="no owner serves and no service definition exists"
      pending={false}
      onRetry={() => {}}
      serviceState={stoppedService}
      onStart={() => {}}
      onToggleEnablement={() => {}}
      enablement={{ enablement: "unknown", detail: "the manager did not answer" }}
    />
  </section>

  <Separator />

  <section aria-label="Unavailable drive, missing definition" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Unavailable — no service definition</h2>
    <UnavailableView
      driveLabel="/drives/alpha"
      detail={null}
      pending={false}
      onRetry={() => {}}
      serviceState={missingService}
      canReinstall={false}
      onReinstall={() => {}}
    />
  </section>

  <Separator />

  <section id="first-run" aria-label="Status, first run" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Status — first run</h2>
    <StatusView
      snapshot={{ data: statusFirstRun, observedAtMs: Date.now() }}
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onPolicyPin={() => ok<PolicyCounts>([1, 0, 1, 0])}
      onPolicyUnpin={() => ok<PolicyCounts>([1, 1, 1, 0])}
      onPolicyEvict={() => ok<PolicyCounts>([1, 1, 1, 0])}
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
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onPolicyPin={() => ok<PolicyCounts>([1, 0, 1, 0])}
      onPolicyUnpin={() => ok<PolicyCounts>([1, 1, 1, 0])}
      onPolicyEvict={() => ok<PolicyCounts>([1, 1, 1, 0])}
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
      availability="available"
      pending={false}
      error={null}
      transportNotice={null}
      onRefresh={() => {}}
      onPolicyPin={() => ok<PolicyCounts>([1, 0, 1, 0])}
      onPolicyUnpin={() => ok<PolicyCounts>([1, 1, 1, 0])}
      onPolicyEvict={() => ok<PolicyCounts>([1, 1, 1, 0])}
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

  <section id="storage" aria-label="Settings, members and share" class="flex flex-col gap-3">
    <h2 class="text-lg font-semibold">Settings — members and share (owner)</h2>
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
      onInvite={async () => demoReport()}
      onReissue={async () => demoReport()}
      onPairingExport={async () => demoReport()}
      onDriveExport={neverReport}
      onRemove={async () => demoReport()}
      onRotate={async () => demoReport()}
      onSetOwner={async () => demoReport()}
      onMemberRead={async () => demoReport()}
      onApply={async (_update: SparseUpdateArgs) => ({
        result: { result: "applied", detail: "saved" },
        observed: { state: "nofile", path: "/x/settings.json" },
      })}
      session={{ state: "unlocked", detail: "open" }}
      onRestartService={async () => null}
      onRefreshDrives={() => {}}
      diagnosticsSnapshot={null}
      finderIntegration={null}
      socketResolution={null}
      onRefreshDiagnostics={async () => null}
      onDiagnosticsSet={async () => ({ ok: true, value: "default" })}
      onExport={async () => ({ state: "failed", reason: "preview never exports" })}
    />
  </section>
</div>
