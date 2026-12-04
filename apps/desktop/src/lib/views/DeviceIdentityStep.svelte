<!-- Device identity ensure step: the merged first-run identity
conditional, rendered inside the Add drive page where no verified
identity exists yet (or the pair is half-present). Create (generate
or choose a passphrase, write-down proof, recovery acknowledgement,
atomic commit) or restore (pick files, verify, adopt) — the same
backend boundary the old wizard used, with the same gates, minus
the stages. Discard clears held secrets; nothing commits before the
explicit finish. Secrets travel as memory only, never persisted
here; the commit sends the passphrase once (stdin pipe, never
argv). -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import * as InputGroup from "$lib/components/ui/input-group/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as RadioGroup from "$lib/components/ui/radio-group/index.js";
  import * as Collapsible from "$lib/components/ui/collapsible/index.js";
  import * as AlertDialog from "$lib/components/ui/alert-dialog/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import { Checkbox } from "$lib/components/ui/checkbox/index.js";
  import { Separator } from "$lib/components/ui/separator/index.js";
  import CredentialStorageToggle from "./credential-storage-toggle.svelte";
  import type { KeyDefaults, OnboardingReport } from "$lib/ipc/results.js";
  import type { OnboardingAdoptArgs, OnboardingCommitArgs, OnboardingVerifyArgs } from "$lib/ipc/operations.js";
  import type { CredentialMode } from "$lib/ipc/provisioning-args.js";
  import { pickExistingFile } from "$lib/ipc/files.js";
  import { withDevCliHint } from "./format.js";
  import {
    identityCreateVerified,
    identityRestoreVerified,
    restoreFilesChosen,
    writeDownProofOk,
    type IdentityPath,
  } from "./onboarding-states.js";
  import KeyRoundIcon from "@lucide/svelte/icons/key-round";
  import LockKeyholeIcon from "@lucide/svelte/icons/lock-keyhole";
  import FolderOpenIcon from "@lucide/svelte/icons/folder-open";
  import CopyIcon from "@lucide/svelte/icons/copy";
  import ChevronDownIcon from "@lucide/svelte/icons/chevron-down";
  import ShieldAlertIcon from "@lucide/svelte/icons/shield-alert";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";
  import PlusIcon from "@lucide/svelte/icons/plus";

  interface VerifiedIdentity {
    identityFile: string;
    passphraseFile: string;
  }

  interface Props {
    defaults: KeyDefaults;
    pending: boolean;
    /** Non-null once the pair verified this session; the step collapses to a summary. */
    verified: VerifiedIdentity | null;
    /** Half-present or unreadable pair: offer adopt-a-pair or create-new instead of generate-inline. */
    fixMode: boolean;
    credentialMode: CredentialMode;
    onCredentialMode: (next: CredentialMode) => void;
    onNewPassphrase: () => Promise<OnboardingReport>;
    onCommit: (args: OnboardingCommitArgs) => Promise<OnboardingReport>;
    onVerify: (args: OnboardingVerifyArgs) => Promise<OnboardingReport>;
    onAdopt: (args: OnboardingAdoptArgs) => Promise<OnboardingReport>;
    onReveal: (path: string) => Promise<boolean>;
    onIdentityReady: (identityFile: string, passphraseFile: string) => void;
    /** Destructive create-new path (fix mode): the caller retargets defaults at `-new` siblings. */
    onCreateNew: () => void;
  }

  let {
    defaults,
    pending,
    verified,
    fixMode,
    credentialMode,
    onCredentialMode,
    onNewPassphrase,
    onCommit,
    onVerify,
    onAdopt,
    onReveal,
    onIdentityReady,
    onCreateNew,
  }: Props = $props();

  let choice = $state<IdentityPath>("create");
  // Restore branch: user-picked existing files (paths only).
  let restoreIdentityFile = $state("");
  let restorePassphraseFile = $state("");
  // Passphrase branch: generated (default per design) vs custom.
  let useGenerated = $state(true);
  let generatedPassphrase: string | null = $state(null);
  let customPassphrase = $state("");
  let customConfirm = $state("");
  let showPassphrase = $state(false);
  // Recovery acknowledgement plus the write-down proof.
  let acknowledged = $state(false);
  let showDetails = $state(false);
  let confirmPassphrase = $state("");
  let verifiedRestore = $state(false);
  let working = $state(false);
  let helper: string | null = $state(null);
  let commitError: string | null = $state(null);
  let confirmNew = $state(false);
  let confirmDiscard = $state(false);

  const busy = $derived(pending || working);

  function effectivePassphrase(): string | null {
    if (choice === "restore") return null;
    return useGenerated ? generatedPassphrase : customPassphrase;
  }

  function customError(): string | null {
    if (useGenerated) return null;
    if (customPassphrase === "") return "Enter a passphrase, or choose Generate one for me.";
    if (customPassphrase.length < 12) return "Short passphrases can be guessed if someone gets a copy of your files — 12 characters is the floor; longer is better.";
    if (customPassphrase !== customConfirm) return "The two passphrases do not match.";
    if (customPassphrase.includes("\n") || customPassphrase.includes("\r")) return "The passphrase must not contain line breaks.";
    return null;
  }

  function clearSecrets(): void {
    generatedPassphrase = null;
    customPassphrase = "";
    customConfirm = "";
    confirmPassphrase = "";
    acknowledged = false;
  }

  async function ensureGenerated(): Promise<boolean> {
    if (!useGenerated || generatedPassphrase !== null) return true;
    working = true;
    helper = null;
    try {
      const report = await onNewPassphrase();
      const result = report.result;
      if (result.result === "completed" && result.passphrase !== null) {
        generatedPassphrase = result.passphrase;
        return true;
      }
      helper = describeReport(report, "Could not generate a passphrase.");
      return false;
    } catch (failure: unknown) {
      helper = failure instanceof Error ? failure.message : String(failure);
      return false;
    } finally {
      working = false;
    }
  }

  function describeReport(report: OnboardingReport, prefix: string): string {
    const result = report.result;
    switch (result.result) {
      case "completed":
        return `${prefix} ${result.detail}`;
      case "expectedfailure":
        return `${prefix} ${result.detail}`;
      case "versionmismatch":
        return `Version mismatch (reinstall the matched pair): ${withDevCliHint(result.reason)}`;
      case "unknown":
        return `Outcome unknown: ${result.detail}`;
    }
  }

  async function browse(set: (path: string) => void, title: string): Promise<void> {
    const picked = await pickExistingFile(title);
    if (picked !== null) set(picked);
  }

  async function copyText(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      helper = "Copied — for pasting into your password manager. Your stored copy is the backup, not the clipboard.";
      // Best-effort clear where the platform allows; clipboard
      // managers may keep copies, so the stored copy stays the
      // backup. Never promised as a guarantee.
      window.setTimeout(() => {
        void navigator.clipboard.writeText("").catch(() => {});
      }, 30000);
    } catch {
      helper = "Copy failed — select the passphrase and copy it by hand.";
    }
  }

  async function verifyRestorePair(): Promise<boolean> {
    helper = null;
    commitError = null;
    if (!restoreFilesChosen(restoreIdentityFile, restorePassphraseFile)) {
      helper = "Choose both files belonging to the identity you want to restore on this machine.";
      return false;
    }
    working = true;
    try {
      const report = await onVerify({ identityFile: restoreIdentityFile, passphraseFile: restorePassphraseFile });
      if (report.result.result === "completed") {
        verifiedRestore = true;
        return true;
      }
      helper = describeReport(report, "Those files did not verify.");
      return false;
    } catch (failure: unknown) {
      helper = failure instanceof Error ? failure.message : String(failure);
      return false;
    } finally {
      working = false;
    }
  }

  async function adoptRestorePair(): Promise<void> {
    helper = null;
    commitError = null;
    if (!acknowledged) {
      helper = "Confirm you have stored your passphrase somewhere safe before finishing.";
      return;
    }
    working = true;
    try {
      const verify = await onVerify({ identityFile: restoreIdentityFile, passphraseFile: restorePassphraseFile });
      const report = await onAdopt({ identityFile: restoreIdentityFile, passphraseFile: restorePassphraseFile });
      if (identityRestoreVerified(verify, report)) {
        const done = { identityFile: restoreIdentityFile, passphraseFile: restorePassphraseFile };
        clearSecrets();
        onIdentityReady(done.identityFile, done.passphraseFile);
        return;
      }
      commitError = describeReport(report, "The restored files were not adopted.");
    } catch (failure: unknown) {
      commitError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      working = false;
    }
  }

  async function finishCreate(): Promise<void> {
    helper = null;
    commitError = null;
    if (!defaults.usable) {
      helper = "Could not determine this device's credential locations: no home directory resolves. Fix the environment and retry — nothing was written.";
      return;
    }
    if (!acknowledged) {
      helper = "Confirm you have stored your passphrase somewhere safe before finishing.";
      return;
    }
    const passphrase = effectivePassphrase();
    if (passphrase === null || passphrase === "") {
      helper = useGenerated
        ? "No generated passphrase is ready — generate one above first."
        : (customError() ?? "Enter a passphrase.");
      return;
    }
    if (!useGenerated) {
      const problem = customError();
      if (problem !== null) {
        helper = problem;
        return;
      }
    }
    // Write-down proof: the re-typed copy must match before
    // anything commits. The stored copy is the backup, so a
    // mismatch means the backup is wrong — never commit it.
    if (!writeDownProofOk(passphrase, confirmPassphrase)) {
      helper = "That does not match the passphrase — check your stored copy and re-type it.";
      return;
    }
    working = true;
    try {
      // Atomic step: commit writes, verifies, and adopts in one
      // backend call, so no close window can orphan the pair.
      const report = await onCommit({ identityFile: defaults.identity_file, passphraseFile: defaults.passphrase_file, passphrase });
      if (identityCreateVerified(report)) {
        const done = { identityFile: defaults.identity_file, passphraseFile: defaults.passphrase_file };
        clearSecrets();
        onIdentityReady(done.identityFile, done.passphraseFile);
        return;
      }
      commitError = describeReport(report, "Could not write the credential files.");
    } catch (failure: unknown) {
      commitError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      working = false;
    }
  }

  // Verify-only recovery after a failed commit: the commit refuses
  // to overwrite, so re-running it refuses too. Adopt verifies the
  // existing files and records them without writing anything.
  async function verifyExisting(): Promise<void> {
    commitError = null;
    working = true;
    try {
      const check = await onAdopt({ identityFile: defaults.identity_file, passphraseFile: defaults.passphrase_file });
      if (check.result.result === "completed") {
        onIdentityReady(defaults.identity_file, defaults.passphrase_file);
        return;
      }
      commitError = describeReport(check, "The files are still not readable.");
    } catch (failure: unknown) {
      commitError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      working = false;
    }
  }

  async function createPressed(): Promise<void> {
    if (useGenerated && generatedPassphrase === null) {
      const ok = await ensureGenerated();
      if (!ok) return;
    }
    await finishCreate();
  }

  function discard(): void {
    clearSecrets();
    choice = "create";
    restoreIdentityFile = "";
    restorePassphraseFile = "";
    verifiedRestore = false;
    helper = null;
    commitError = null;
    confirmDiscard = false;
  }
</script>

<Card.Root class="mt-6">
  <Card.Header>
    <Card.Title class="text-xl">
      {verified !== null ? "Device identity verified" : fixMode ? "Fix this device's identity" : "This device needs its own identity"}
    </Card.Title>
    <Card.Description>
      {#if verified !== null}
        The identity below unlocks this device's drives. Create or join a drive to continue.
      {:else if fixMode}
        Wyrd cannot use the expected identity files — pick the pair this device should use, or start over with a new identity.
      {:else}
        This device needs its own identity to join drives. It is ensured once, here, before the first drive.
      {/if}
    </Card.Description>
  </Card.Header>
  <Card.Content class="flex flex-col gap-5">
    {#if verified !== null}
      <p class="text-sm">
        Identity files <span class="font-normal text-muted-foreground">— Stored on this device:</span>
      </p>
      <div class="flex flex-wrap items-center gap-2">
        <span class="min-w-0 truncate rounded-md bg-muted/60 px-2 py-1 font-mono text-xs">
          {verified.identityFile}
        </span>
        <span class="min-w-0 truncate rounded-md bg-muted/60 px-2 py-1 font-mono text-xs">
          {verified.passphraseFile}
        </span>
        <Button
          variant="outline"
          size="sm"
          disabled={busy}
          onclick={() => void onReveal(verified.identityFile).then((ok) => { if (!ok) helper = "Could not open the file manager — the files are still at the path above."; })}
        >
          Show in Finder
        </Button>
      </div>
      {#if helper !== null}
        <Alert.Root>
          <CircleAlertIcon />
          <Alert.Description class="text-foreground/80">{helper}</Alert.Description>
        </Alert.Root>
      {/if}
    {:else}
      {#if !fixMode}
        <div class="rounded-xl border border-border bg-muted/40 p-4">
          <p class="text-sm font-semibold">This device is recognized by a public identity key and a private key.</p>
          <div class="mt-3 grid gap-3 sm:grid-cols-2">
            <div class="flex gap-2.5">
              <span class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-background text-muted-foreground ring-1 ring-border">
                <KeyRoundIcon class="size-4" />
              </span>
              <div class="min-w-0">
                <p class="text-sm font-semibold">Identity key</p>
                <p class="mt-0.5 text-xs leading-relaxed text-muted-foreground">
                  A device is recognized by its public identity key. The corresponding private key
                  material, kept in the identity file and protected by the passphrase, proves that
                  the device controls that identity. It was generated randomly and cannot be
                  recreated from your passphrase.
                </p>
              </div>
            </div>
            <div class="flex gap-2.5">
              <span class="flex size-8 shrink-0 items-center justify-center rounded-lg bg-background text-muted-foreground ring-1 ring-border">
                <LockKeyholeIcon class="size-4" />
              </span>
              <div class="min-w-0">
                <p class="text-sm font-semibold">Unlock passphrase</p>
                <p class="mt-0.5 text-xs leading-relaxed text-muted-foreground">
                  protects access to this device's private key material. It does not replace or
                  recover that key.
                </p>
              </div>
            </div>
          </div>
          <p class="mt-3 text-sm leading-relaxed">
            You need both — a backup of the identity files <em>and</em> the passphrase — to restore
            access from a backup.
          </p>
          <Separator class="my-3" />
          <div class="grid gap-4 sm:grid-cols-2">
            <div>
              <p class="text-sm font-semibold">On this device:</p>
              <p class="mt-1 text-sm leading-relaxed text-muted-foreground">
                Wyrd remembers your passphrase so you can use your drives without entering it each time.
                Your identity files are accessible to your user account — anyone or anything with your login's file access can use them.
                Full-disk encryption and your login are the actual protection here.
              </p>
            </div>
            <div>
              <p class="text-sm font-semibold">On another device:</p>
              <p class="mt-1 text-sm leading-relaxed text-muted-foreground">
                you'll need your backed-up identity files and passphrase to restore this device's
                identity. The copy you store elsewhere is what saves you on a new machine or after a
                reinstall.
              </p>
            </div>
          </div>
        </div>
      {/if}

      {#if !fixMode}
        <Field.Set>
          <Field.Legend variant="label">How should this device start?</Field.Legend>
          <RadioGroup.Root
            value={choice}
            onValueChange={(value) => (choice = value === "restore" ? "restore" : "create")}
            disabled={busy}
          >
            <Field.Label for="device-identity-create">
              <Field.Field orientation="horizontal">
                <Field.Content>
                  <Field.Title>Create a new identity</Field.Title>
                  <Field.Description>Create a new identity for this device.</Field.Description>
                </Field.Content>
                <RadioGroup.Item value="create" id="device-identity-create" disabled={busy} />
              </Field.Field>
            </Field.Label>
            <Field.Label for="device-identity-restore">
              <Field.Field orientation="horizontal">
                <Field.Content>
                  <Field.Title>Restore from backup</Field.Title>
                  <Field.Description>Bring back an identity you backed up before.</Field.Description>
                </Field.Content>
                <RadioGroup.Item value="restore" id="device-identity-restore" disabled={busy} />
              </Field.Field>
            </Field.Label>
          </RadioGroup.Root>
        </Field.Set>
      {/if}

      {#if fixMode || choice === "restore"}
        <div class="rounded-xl border border-border p-4">
          <h2 class="text-sm font-semibold">Restore from backup</h2>
          <p class="mt-1 text-sm">Choose the files belonging to the identity you want to restore on this machine.</p>
          <p class="mt-1 text-sm text-muted-foreground">
            Restoring brings back this identity on this machine. A second device that stays in use needs its own identity — admit it to your drives instead of copying these files.
          </p>
          <Field.Group class="mt-3">
            <Field.Field>
              <Field.Label for="device-restore-identity">Identity file</Field.Label>
              <InputGroup.Root>
                <InputGroup.Input
                  id="device-restore-identity"
                  bind:value={restoreIdentityFile}
                  disabled={busy}
                  placeholder={defaults.identity_file}
                  autocomplete="off"
                  spellcheck={false}
                  class="font-mono text-xs"
                />
                <InputGroup.Addon align="inline-end">
                  <InputGroup.Button variant="secondary" size="xs" disabled={busy} onclick={() => void browse((p) => (restoreIdentityFile = p), "Identity file")}>
                    <FolderOpenIcon data-icon="inline-start" />
                    Browse…
                  </InputGroup.Button>
                </InputGroup.Addon>
              </InputGroup.Root>
            </Field.Field>
            <Field.Field>
              <Field.Label for="device-restore-passphrase">Passphrase file</Field.Label>
              <InputGroup.Root>
                <InputGroup.Input
                  id="device-restore-passphrase"
                  bind:value={restorePassphraseFile}
                  disabled={busy}
                  placeholder={defaults.passphrase_file}
                  autocomplete="off"
                  spellcheck={false}
                  class="font-mono text-xs"
                />
                <InputGroup.Addon align="inline-end">
                  <InputGroup.Button variant="secondary" size="xs" disabled={busy} onclick={() => void browse((p) => (restorePassphraseFile = p), "Passphrase file")}>
                    <FolderOpenIcon data-icon="inline-start" />
                    Browse…
                  </InputGroup.Button>
                </InputGroup.Addon>
              </InputGroup.Root>
            </Field.Field>
          </Field.Group>
          {#if verifiedRestore}
            <p class="mt-3 text-sm text-muted-foreground">
              Identity files are readable:
              <span class="font-mono text-xs">{restoreIdentityFile}</span>
              and
              <span class="font-mono text-xs">{restorePassphraseFile}</span>.
            </p>
          {/if}
        </div>
      {/if}

      {#if !fixMode && choice === "create"}
        <div class="rounded-xl border border-border p-4">
          <Field.Set>
            <Field.Legend variant="label">Choose a passphrase</Field.Legend>
            <Field.Description>
              This device will remember it so you don't type it each launch. Short passphrases can be
              guessed if someone gets a copy of your files — 12 characters is the floor; longer is
              better.
            </Field.Description>
            <RadioGroup.Root
              value={useGenerated ? "generated" : "custom"}
              onValueChange={(value) => {
                useGenerated = value === "generated";
                helper = null;
              }}
              disabled={busy}
            >
              <Field.Label for="device-passphrase-generated">
                <Field.Field orientation="horizontal">
                  <Field.Content>
                    <Field.Title>Generate one for me</Field.Title>
                    <Field.Description>Generated locally; write it down for another machine.</Field.Description>
                  </Field.Content>
                  <RadioGroup.Item value="generated" id="device-passphrase-generated" disabled={busy} />
                </Field.Field>
              </Field.Label>
              <Field.Label for="device-passphrase-custom">
                <Field.Field orientation="horizontal">
                  <Field.Content>
                    <Field.Title>Choose my own</Field.Title>
                    <Field.Description>Use something you already keep safe.</Field.Description>
                  </Field.Content>
                  <RadioGroup.Item value="custom" id="device-passphrase-custom" disabled={busy} />
                </Field.Field>
              </Field.Label>
            </RadioGroup.Root>
          </Field.Set>

          {#if useGenerated}
            {#if generatedPassphrase !== null}
              <div class="mt-3 rounded-xl border border-primary/30 bg-primary/5 p-4">
                <p class="text-sm font-semibold">
                  Your generated passphrase
                  <span class="font-normal text-muted-foreground">— generated locally on this device</span>
                </p>
                <p
                  class="mt-2 rounded-lg bg-background/70 px-3 py-2 font-mono text-base tracking-wide select-all"
                  aria-live="polite"
                >{generatedPassphrase}</p>
                <div class="mt-3 flex flex-wrap gap-2">
                  <Button variant="outline" size="sm" disabled={busy} onclick={() => void copyText(generatedPassphrase ?? "")}>
                    <CopyIcon data-icon="inline-start" />
                    Copy — for pasting into your password manager
                  </Button>
                  <Button
                    variant="ghost"
                    size="sm"
                    disabled={busy}
                    onclick={() => {
                      generatedPassphrase = null;
                      void ensureGenerated();
                    }}
                  >
                    Generate another
                  </Button>
                </div>
                <p class="mt-3 text-sm leading-relaxed">
                  Write it down or save it somewhere safe: this copy is for a new machine or a reinstall.
                  This device remembers it for daily use. (The clipboard clears itself where the platform allows; clipboard managers may keep copies — your stored copy is the backup, not the clipboard.)
                </p>
              </div>
            {:else}
              <p class="mt-3 text-sm text-muted-foreground">
                A passphrase will be generated on this device when you continue — nothing is written
                yet.
              </p>
            {/if}
          {:else}
            <Field.Group class="mt-3">
              <Field.Field>
                <Field.Label for="device-custom-passphrase">Passphrase</Field.Label>
                <Input
                  id="device-custom-passphrase"
                  type={showPassphrase ? "text" : "password"}
                  bind:value={customPassphrase}
                  disabled={busy}
                  autocomplete="new-password"
                />
              </Field.Field>
              <Field.Field>
                <Field.Label for="device-custom-confirm">Confirm passphrase</Field.Label>
                <Input
                  id="device-custom-confirm"
                  type={showPassphrase ? "text" : "password"}
                  bind:value={customConfirm}
                  disabled={busy}
                  autocomplete="new-password"
                />
              </Field.Field>
              <Field.Field orientation="horizontal">
                <Checkbox id="device-show-passphrase" bind:checked={showPassphrase} disabled={busy} />
                <Field.Label for="device-show-passphrase" class="font-normal">Show passphrase</Field.Label>
              </Field.Field>
            </Field.Group>
          {/if}
        </div>

        <div class="rounded-xl border border-border bg-muted/40 px-4 py-3 text-sm">
          <p class="text-sm font-semibold">Plan for losing this device</p>
          <Alert.Root class="mt-2">
            <ShieldAlertIcon />
            <Alert.Title>Wyrd cannot recover this device's identity for you.</Alert.Title>
            <Alert.Description class="space-y-1 text-foreground/80 [&_p:not(:last-child)]:mb-1">
              <p>To restore it, you need a backup of your identity files and your passphrase.</p>
              <p>If you lose either one, Wyrd cannot restore your identity.</p>
              <p class="font-medium text-foreground">
                Keep your identity files and passphrase in separate places.
              </p>
            </Alert.Description>
          </Alert.Root>
          <p class="mt-2">
            Identity files will be created at:
            <span class="font-mono text-xs">{defaults.identity_file}</span>
            (created when you finish)
          </p>
          <Collapsible.Root bind:open={showDetails}>
            <Collapsible.Trigger>
              {#snippet child({ props })}
                <Button {...props} variant="ghost" size="sm" class="-ml-2 px-2 text-muted-foreground">
                  Details — what restore does and doesn't cover
                  <ChevronDownIcon
                    data-icon="inline-end"
                    class={showDetails ? "rotate-180 transition-transform" : "transition-transform"}
                  />
                </Button>
              {/snippet}
            </Collapsible.Trigger>
            <Collapsible.Content>
              <ul class="mt-2 flex list-disc flex-col gap-1.5 pl-5 text-sm text-muted-foreground">
                <li>
                  Restoring the identity alone doesn't bring back drive contents: those need a
                  surviving copy (another member's device, a vault) or a fresh invitation.
                </li>
                <li>
                  An identity removed from its drives cannot regain access to them: that drive needs a
                  new identity admitted by its owner.
                </li>
                <li>Guardian recovery (trusted contacts) is planned for a later release.</li>
              </ul>
            </Collapsible.Content>
          </Collapsible.Root>
          {#if useGenerated && generatedPassphrase !== null}
            <div class="mt-2">
              <p class="text-sm">
                Your passphrase, again:
                <span class="font-mono">{generatedPassphrase}</span>
              </p>
            </div>
          {/if}
          <Field.Field class="mt-2">
            <Field.Label for="device-recovery-confirm">Confirm your passphrase</Field.Label>
            <Input
              id="device-recovery-confirm"
              type={showPassphrase ? "text" : "password"}
              bind:value={confirmPassphrase}
              disabled={busy}
              autocomplete="new-password"
              placeholder="Re-type the passphrase from your stored copy"
            />
            <Field.Description>
              Proves the stored copy is right before anything is written — type it from your
              backup, not from memory.
            </Field.Description>
          </Field.Field>
        </div>
      {/if}

      {#if !fixMode && choice === "restore" && !verifiedRestore}
        <div class="flex justify-end">
          <Button size="sm" disabled={busy} onclick={() => void verifyRestorePair()}>
            Verify files
          </Button>
        </div>
      {/if}

      <Field.Field>
        <Field.Label for="device-credential-backend">Where should new drives keep their credentials?</Field.Label>
        <CredentialStorageToggle
          useStore={credentialMode === "store"}
          onSelect={(next) => onCredentialMode(next ? "store" : "file")}
          storeLabel="OS credential store (recommended)"
        />
        <Field.Description>
          The OS credential store is preselected: new drives unlock at login with no passphrase
          file on disk, seeded from this device's verified identity. Credential files stay for
          operator deployments.
        </Field.Description>
      </Field.Field>

      {#if fixMode || choice === "restore"}
        <Field.Field orientation="horizontal" class="rounded-xl border border-border p-3">
          <Checkbox id="device-restore-acknowledged" bind:checked={acknowledged} disabled={busy} />
          <Field.Content>
            <Field.Label for="device-restore-acknowledged" class="leading-relaxed font-normal">
              I've stored my passphrase somewhere safe, and I understand Wyrd cannot recover this device's identity if I lose my identity-file backup or my passphrase.
            </Field.Label>
          </Field.Content>
        </Field.Field>
      {/if}

      {#if !fixMode && choice === "create"}
        <Field.Field orientation="horizontal" class="rounded-xl border border-border p-3">
          <Checkbox id="device-create-acknowledged" bind:checked={acknowledged} disabled={busy} />
          <Field.Content>
            <Field.Label for="device-create-acknowledged" class="leading-relaxed font-normal">
              I've stored my passphrase somewhere safe, and I understand Wyrd cannot recover this device's identity if I lose my identity-file backup or my passphrase.
            </Field.Label>
          </Field.Content>
        </Field.Field>
      {/if}

      {#if helper !== null}
        <Alert.Root>
          <CircleAlertIcon />
          <Alert.Description class="text-foreground/80">{helper}</Alert.Description>
        </Alert.Root>
      {/if}
      {#if commitError !== null}
        <Alert.Root variant="destructive">
          <CircleAlertIcon />
          <Alert.Description>{commitError}</Alert.Description>
          {#if !fixMode && choice === "create"}
            <div class="mt-2">
              <Button variant="outline" size="sm" disabled={busy} onclick={() => void verifyExisting()}>
                Verify the existing files
              </Button>
            </div>
          {/if}
        </Alert.Root>
      {/if}
    {/if}
  </Card.Content>
  <Card.Footer class="justify-between">
    {#if verified !== null}
      <span class="text-xs text-muted-foreground">Verified — create or join a drive below.</span>
    {:else}
      <Button variant="ghost" size="sm" disabled={busy} onclick={() => (confirmDiscard = true)}>Discard</Button>
      <div class="flex gap-2">
        {#if fixMode}
          <Button variant="outline" size="sm" disabled={busy} onclick={() => (confirmNew = true)}>
            <PlusIcon data-icon="inline-start" />
            Create a new identity instead…
          </Button>
          <Button
            size="sm"
            disabled={busy}
            onclick={() => void adoptRestorePair()}
          >
            {working ? "Checking…" : "Verify and adopt"}
          </Button>
        {:else if choice === "restore"}
          <Button
            size="sm"
            disabled={busy}
            onclick={() => void adoptRestorePair()}
          >
            {working ? "Checking…" : verifiedRestore ? "Adopt identity" : "Verify and adopt"}
          </Button>
        {:else}
          <Button size="sm" disabled={busy} onclick={() => void createPressed()}>
            {working ? "Finishing…" : "Create identity"}
          </Button>
        {/if}
      </div>
    {/if}
  </Card.Footer>
</Card.Root>

{#if fixMode}
  <AlertDialog.Root bind:open={confirmNew}>
    <AlertDialog.Content size="sm">
      <AlertDialog.Header>
        <AlertDialog.Title>Create a new identity instead?</AlertDialog.Title>
        <AlertDialog.Description>
          This will not restore your existing identity, and your old file will be kept where it is.
          Drives that trusted the old identity will not recognize this one — they would need to admit it as a new device.
          This cannot be undone.
        </AlertDialog.Description>
      </AlertDialog.Header>
      <AlertDialog.Footer>
        <AlertDialog.Cancel>Cancel</AlertDialog.Cancel>
        <AlertDialog.Action
          variant="destructive"
          onclick={() => {
            // bits-ui's Action does not close the root; the caller
            // owns the bound open state.
            confirmNew = false;
            onCreateNew();
          }}
        >
          Create new identity
        </AlertDialog.Action>
      </AlertDialog.Footer>
    </AlertDialog.Content>
  </AlertDialog.Root>
{/if}

<AlertDialog.Root bind:open={confirmDiscard}>
  <AlertDialog.Content size="sm">
    <AlertDialog.Header>
      <AlertDialog.Title>Discard and start over?</AlertDialog.Title>
      <AlertDialog.Description>
        The identity is not saved yet{useGenerated && generatedPassphrase !== null ? " and anything generated will be lost" : ""}.
        Starting over leaves nothing behind.
      </AlertDialog.Description>
    </AlertDialog.Header>
    <AlertDialog.Footer>
      <AlertDialog.Cancel>Keep going</AlertDialog.Cancel>
      <AlertDialog.Action
        variant="destructive"
        onclick={() => {
          // bits-ui's Action does not close the root; the caller
          // owns the bound open state.
          discard();
        }}
      >
        Discard
      </AlertDialog.Action>
    </AlertDialog.Footer>
  </AlertDialog.Content>
</AlertDialog.Root>
