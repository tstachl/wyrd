<!-- External-drive adoption guard: a drive set up outside the
shell must never invite a second identity. Name the discovered
drive, ask for the identity files it uses, verify and record the
pair — no generation, no new identity, no drive actions, no
registry rewrite. -->
<script lang="ts">
  import { Button } from "$lib/components/ui/button/index.js";
  import * as Card from "$lib/components/ui/card/index.js";
  import * as Field from "$lib/components/ui/field/index.js";
  import * as InputGroup from "$lib/components/ui/input-group/index.js";
  import * as Alert from "$lib/components/ui/alert/index.js";
  import { Input } from "$lib/components/ui/input/index.js";
  import type { ExternalDriveView, KeyDefaults, OnboardingReport } from "$lib/ipc/results.js";
  import type { OnboardingAdoptArgs, OnboardingVerifyArgs } from "$lib/ipc/operations.js";
  import { pickExistingFile } from "$lib/ipc/files.js";
  import { withDevCliHint } from "./format.js";
  import { describeAdoptedDrive } from "./onboarding-gate.js";
  import { identityRestoreVerified, restoreFilesChosen } from "./onboarding-states.js";
  import FolderOpenIcon from "@lucide/svelte/icons/folder-open";
  import CircleAlertIcon from "@lucide/svelte/icons/circle-alert";

  interface Props {
    defaults: KeyDefaults;
    externalDrive: ExternalDriveView;
    pending: boolean;
    onVerify: (args: OnboardingVerifyArgs) => Promise<OnboardingReport>;
    onAdopt: (args: OnboardingAdoptArgs) => Promise<OnboardingReport>;
    onDone: (identityFile: string, passphraseFile: string) => void;
  }

  let { defaults, externalDrive, pending, onVerify, onAdopt, onDone }: Props = $props();

  let identityFile = $state("");
  let passphraseFile = $state("");
  let working = $state(false);
  let helper: string | null = $state(null);
  let commitError: string | null = $state(null);

  const busy = $derived(pending || working);

  async function browse(set: (path: string) => void, title: string): Promise<void> {
    const picked = await pickExistingFile(title);
    if (picked !== null) set(picked);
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

  async function verifyAndAdopt(): Promise<void> {
    helper = null;
    commitError = null;
    if (!restoreFilesChosen(identityFile, passphraseFile)) {
      helper = "Choose the identity file and passphrase file this drive uses.";
      return;
    }
    working = true;
    try {
      const verify = await onVerify({ identityFile, passphraseFile });
      if (verify.result.result !== "completed") {
        helper = describeReport(verify, "Those files did not verify.");
        return;
      }
      const report = await onAdopt({ identityFile, passphraseFile });
      if (identityRestoreVerified(verify, report)) {
        onDone(identityFile, passphraseFile);
        return;
      }
      commitError = describeReport(report, "The files were not adopted.");
    } catch (failure: unknown) {
      commitError = failure instanceof Error ? failure.message : String(failure);
    } finally {
      working = false;
    }
  }
</script>

<div class="mx-auto w-full max-w-3xl">
  <Card.Root class="mt-6">
    <Card.Header>
      <Card.Title class="text-xl">Adopt a drive on this device</Card.Title>
      <Card.Description>
        This device already serves a drive. Remember the identity it uses instead of creating a second one.
      </Card.Description>
    </Card.Header>
    <Card.Content class="flex flex-col gap-5">
      <Alert.Root>
        <Alert.Description class="text-foreground/80">{describeAdoptedDrive(externalDrive)}</Alert.Description>
      </Alert.Root>

      <Field.Group>
        <Field.Field>
          <Field.Label for="adopt-identity">Identity file</Field.Label>
          <InputGroup.Root>
            <InputGroup.Input
              id="adopt-identity"
              bind:value={identityFile}
              disabled={busy}
              placeholder={defaults.identity_file}
              autocomplete="off"
              spellcheck={false}
              class="font-mono text-xs"
            />
            <InputGroup.Addon align="inline-end">
              <InputGroup.Button variant="secondary" size="xs" disabled={busy} onclick={() => void browse((p) => (identityFile = p), "Identity file")}>
                <FolderOpenIcon data-icon="inline-start" />
                Browse…
              </InputGroup.Button>
            </InputGroup.Addon>
          </InputGroup.Root>
        </Field.Field>
        <Field.Field>
          <Field.Label for="adopt-passphrase">Passphrase file</Field.Label>
          <InputGroup.Root>
            <InputGroup.Input
              id="adopt-passphrase"
              bind:value={passphraseFile}
              disabled={busy}
              placeholder={defaults.passphrase_file}
              autocomplete="off"
              spellcheck={false}
              class="font-mono text-xs"
            />
            <InputGroup.Addon align="inline-end">
              <InputGroup.Button variant="secondary" size="xs" disabled={busy} onclick={() => void browse((p) => (passphraseFile = p), "Passphrase file")}>
                <FolderOpenIcon data-icon="inline-start" />
                Browse…
              </InputGroup.Button>
            </InputGroup.Addon>
          </InputGroup.Root>
        </Field.Field>
      </Field.Group>
      <p class="text-sm text-muted-foreground">
        Wyrd verifies both files and remembers their paths. It writes no new identity and changes nothing on the drive.
      </p>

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
        </Alert.Root>
      {/if}
    </Card.Content>
    <Card.Footer class="justify-end">
      <Button size="sm" disabled={busy} onclick={() => void verifyAndAdopt()}>
        {working ? "Checking…" : "Verify and adopt"}
      </Button>
    </Card.Footer>
  </Card.Root>
</div>
