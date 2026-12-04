<!-- Session unlock for definition-less drives: the drive needs its
passphrase to open for this session. The passphrase travels to the
backend once (stdin pipe, never argv), lives in this component's
state only for the entry, and is cleared after every attempt —
success or failure. Never persisted here, never logged. -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import * as InputGroup from "$lib/components/ui/input-group/index.js";
  import { Spinner } from "$lib/components/ui/spinner/index.js";
  import { storeAccountFor } from "./format.js";
  import CredentialStorageToggle from "./credential-storage-toggle.svelte";
  import LockKeyholeIcon from "@lucide/svelte/icons/lock-keyhole";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";
  import type { CredentialReference } from "$lib/ipc/results.js";

  interface Props {
    driveLabel: string;
    /** Registry entry name; derives the store account label. Null where unknown. */
    driveName: string | null;
    /** The locked-gate detail naming both recoveries (session unlock and managed reinstall). */
    detail: string | null;
    pending: boolean;
    /** False where the start-up gate never verified credential paths — file unlock cannot run. Store unlock needs only the drive name. */
    identityReady: boolean;
    /** This drive's credential backend as observed from its deployment
     * config. The backend is fixed at creation, so a known backend
     * leaves no choice to offer. Null until observed. */
    credentialReference: CredentialReference | null;
    /** The last unlock attempt's refused outcome, or null where it completed. */
    unlockError: string | null;
    onUnlock: (passphrase: string, useStore: boolean) => Promise<void>;
    /** Read the deployment config; the view calls it once per drive while the backend is unobserved. */
    onRefreshCredentials: () => void;
  }

  let { driveLabel, driveName, detail, pending, identityReady, credentialReference, unlockError, onUnlock, onRefreshCredentials }: Props = $props();

  let passphrase = $state("");
  let showPassphrase = $state(false);
  let working = $state(false);
  let localError: string | null = $state(null);
  let useStore = $state(true);

  // The backend is fixed at creation: a known backend pins the
  // mode, and only an unobserved backend asks. Read once per drive;
  // a refused read renders its outcome and stays put.
  const knownBackend = $derived(
    credentialReference?.backend === "os-store"
      ? "store"
      : credentialReference?.backend === "file"
        ? "file"
        : null,
  );
  let credAttemptedFor: string | null = $state(null);
  $effect(() => {
    if (knownBackend !== null) {
      useStore = knownBackend === "store";
    }
    if (credentialReference === null && credAttemptedFor !== driveLabel) {
      credAttemptedFor = driveLabel;
      onRefreshCredentials();
    }
  });

  const busy = $derived(pending || working);
  const storeAccount = $derived(driveName === null ? null : storeAccountFor(driveName));
  const canSubmit = $derived(
    passphrase !== "" && !busy && (useStore ? storeAccount !== null : identityReady),
  );

  async function submit(): Promise<void> {
    localError = null;
    if (useStore && storeAccount === null) {
      localError = "This drive has no registry name to derive its store item from.";
      return;
    }
    if (!useStore && !identityReady) {
      localError = "This device's identity is not verified yet — finish the identity check first.";
      return;
    }
    if (passphrase === "") {
      localError = "Enter the drive passphrase to unlock it for this session.";
      return;
    }
    const attempt = passphrase;
    // Clear before the round trip so the secret lives in state for
    // the shortest possible window, whatever the outcome.
    passphrase = "";
    working = true;
    try {
      await onUnlock(attempt, useStore);
    } finally {
      working = false;
    }
  }
</script>

<Card.Root class="mt-6 border-primary/30">
  <Card.Header>
    <Card.Title class="flex items-center gap-2 text-base">
      <LockKeyholeIcon class="size-4" />
      Locked for this session
    </Card.Title>
    <Card.Description>
      <span class="font-mono text-xs">{driveLabel}</span> — this drive isn't running. Unlock it
      with its passphrase for this session.
    </Card.Description>
  </Card.Header>
  <Card.Content class="flex flex-col gap-4">
    {#if detail !== null}
      <details class="text-left text-xs">
        <summary class="cursor-pointer text-muted-foreground underline-offset-4 hover:underline">
          Details
        </summary>
        <p class="mt-1 break-words text-muted-foreground">{detail}</p>
      </details>
    {/if}
    <!-- Toggle extracted to a child component: sibling interactive
      templates inline here break the happy-dom re-registration the
      mounted tests rely on (second mount crashes traversing the
      cloned template). -->
    {#if knownBackend === null}
      <CredentialStorageToggle useStore={useStore} onSelect={(next) => (useStore = next)} />
    {/if}
    {#if useStore}
      <p class="text-xs leading-relaxed text-muted-foreground">
        Loads this drive's identity from its store item — one item per drive,
        never a secret. Only the passphrase below is typed.
      </p>
    {:else}
      <p class="text-xs leading-relaxed text-muted-foreground">
        Operator deployments only: loads the identity from this device's verified
        identity file. Only the passphrase below is typed.
      </p>
    {/if}
    <Field.Field>
      <Field.Label for="unlock-passphrase">Drive passphrase</Field.Label>
      <InputGroup.Root>
        <InputGroup.Input
          id="unlock-passphrase"
          type={showPassphrase ? "text" : "password"}
          bind:value={passphrase}
          disabled={busy}
          autocomplete="current-password"
          placeholder="Enter the drive passphrase"
          onkeydown={(event) => {
            if (event.key === "Enter") void submit();
          }}
        />
        <InputGroup.Addon align="inline-end">
          <InputGroup.Button
            type="button"
            variant="ghost"
            size="sm"
            disabled={busy}
            onclick={() => (showPassphrase = !showPassphrase)}
          >
            {showPassphrase ? "Hide" : "Show"}
          </InputGroup.Button>
        </InputGroup.Addon>
      </InputGroup.Root>
      <Field.Description>
        Typed only — never stored. Rebooting this device or locking the drive locks it
        again. Quitting the app leaves the drive running.
      </Field.Description>
    </Field.Field>
    {#if localError !== null}
      <Alert.Root>
        <CircleAlertIcon />
        <Alert.Description class="text-foreground/80">{localError}</Alert.Description>
      </Alert.Root>
    {/if}
    {#if unlockError !== null}
      <Alert.Root variant="destructive">
        <CircleAlertIcon />
        <Alert.Description>{unlockError}</Alert.Description>
      </Alert.Root>
    {/if}
    {#if !working && !canSubmit}
      <p class="text-xs leading-relaxed text-muted-foreground">
        {#if passphrase === ""}
          Enter the drive passphrase above.
        {:else if useStore && storeAccount === null}
          Unlock needs this drive's registry name to derive its store item.
        {:else}
          Unlock needs this device's verified identity — finish the identity check first.
        {/if}
      </p>
    {/if}
  </Card.Content>
  <Card.Footer class="justify-end">
    <Button size="sm" disabled={!canSubmit} onclick={() => void submit()}>
      {#if working}
        <Spinner data-icon="inline-start" />
        Unlocking…
      {:else}
        <LockKeyholeIcon data-icon="inline-start" />
        Unlock for this session
      {/if}
    </Button>
  </Card.Footer>
</Card.Root>
