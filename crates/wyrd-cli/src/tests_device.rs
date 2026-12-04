use super::commands::device::{
    emit_pairing_material, pairing_material_text, parse_content_id, parse_snapshot_id,
    parse_transition_id, render_pairing_qr, show_plain_text,
};
use super::tests_harness::{write_secret, TempDir};
use super::*;
use wyrd_sync::runtime::EngineError;

/// Two drive directories on one host: an owner drive plus a newcomer
/// that pairs and joins it. One temp root with two subdirs, so the
/// pair can never collide with a sibling test's scratch space.
struct Pair {
    _temp: TempDir,
    owner_drive: PathBuf,
    owner_identity: PathBuf,
    owner_passphrase: PathBuf,
    newcomer_drive: PathBuf,
    newcomer_identity: PathBuf,
    newcomer_passphrase: PathBuf,
    pairing_file: PathBuf,
    invitation_file: PathBuf,
}

impl Pair {
    fn new() -> Self {
        let temp = TempDir::new();
        let owner_identity = temp.0.join("owner-identity");
        let owner_passphrase = temp.0.join("owner-passphrase");
        let newcomer_identity = temp.0.join("newcomer-identity");
        let newcomer_passphrase = temp.0.join("newcomer-passphrase");
        let owner_drive = temp.0.join("owner-drive");
        let newcomer_drive = temp.0.join("newcomer-drive");
        write_secret(&owner_identity, [0x22; 32]);
        write_secret(&owner_passphrase, b"owner-pass\n");
        write_secret(&newcomer_identity, [0x33; 32]);
        write_secret(&newcomer_passphrase, b"newcomer-pass\n");
        command(vec![
            "drive".into(),
            owner_drive.display().to_string(),
            "--identity-file".into(),
            owner_identity.display().to_string(),
            "--passphrase-file".into(),
            owner_passphrase.display().to_string(),
            "init".into(),
        ])
        .unwrap();
        let pairing_file = temp.0.join("pairing");
        let invitation_file = temp.0.join("invitation");
        Pair {
            _temp: temp,
            owner_drive,
            owner_identity,
            owner_passphrase,
            newcomer_drive,
            newcomer_identity,
            newcomer_passphrase,
            pairing_file,
            invitation_file,
        }
    }

    fn owner_member(&self, action: Vec<String>) -> Vec<String> {
        let mut args = vec![
            "member".into(),
            self.owner_drive.display().to_string(),
            "--identity-file".into(),
            self.owner_identity.display().to_string(),
            "--passphrase-file".into(),
            self.owner_passphrase.display().to_string(),
        ];
        args.extend(action);
        args
    }

    fn newcomer_member(&self, action: Vec<String>) -> Vec<String> {
        let mut args = vec![
            "member".into(),
            self.newcomer_drive.display().to_string(),
            "--identity-file".into(),
            self.newcomer_identity.display().to_string(),
            "--passphrase-file".into(),
            self.newcomer_passphrase.display().to_string(),
        ];
        args.extend(action);
        args
    }

    fn newcomer_device(&self, action: Vec<String>) -> Vec<String> {
        let mut args = vec![
            "device".into(),
            self.newcomer_drive.display().to_string(),
            "--identity-file".into(),
            self.newcomer_identity.display().to_string(),
            "--passphrase-file".into(),
            self.newcomer_passphrase.display().to_string(),
        ];
        args.extend(action);
        args
    }

    fn owner_device(&self, action: Vec<String>) -> Vec<String> {
        let mut args = vec![
            "device".into(),
            self.owner_drive.display().to_string(),
            "--identity-file".into(),
            self.owner_identity.display().to_string(),
            "--passphrase-file".into(),
            self.owner_passphrase.display().to_string(),
        ];
        args.extend(action);
        args
    }

    /// The owner's canonical tip epoch, read straight from the
    /// keystore: proves whether an invite path committed anything.
    fn owner_tip_epoch(&self) -> u64 {
        Engine::open_keystore(
            self.owner_drive.clone(),
            "owner-pass",
            read_identity(&self.owner_identity).unwrap(),
        )
        .unwrap()
        .membership_log()
        .known_state()
        .expect("owner tip")
        .epoch
    }
    /// Stage pairing and return the public (device, encryption key)
    /// hex pair the owner invites with.
    fn stage_pairing(&self) -> (String, String) {
        command(self.newcomer_device(vec![
            "pairing-request".into(),
            self.pairing_file.display().to_string(),
        ]))
        .unwrap();
        let pairing = fs::read_to_string(&self.pairing_file).unwrap();
        let mut lines = pairing.lines();
        let device = lines
            .next()
            .and_then(|line| line.strip_prefix("device "))
            .expect("pairing names the device")
            .to_owned();
        let key = lines
            .next()
            .and_then(|line| line.strip_prefix("encryption-key "))
            .expect("pairing names the encryption key")
            .to_owned();
        (device, key)
    }

    /// The full pairing flow through the real command surface: stage
    /// pairing, admit plus invitation file, join. Returns the
    /// newcomer's (device, encryption key) for caller assertions.
    fn pair_and_join(&self) -> (DeviceId, wyrd_format::DeviceEncryptionKey) {
        let (device, key) = self.stage_pairing();
        command(self.owner_member(vec![
            "invite".into(),
            device.clone(),
            key.clone(),
            self.invitation_file.display().to_string(),
        ]))
        .unwrap();
        command(self.newcomer_device(vec![
            "join".into(),
            self.invitation_file.display().to_string(),
        ]))
        .unwrap();
        (
            parse_device_id(&device).unwrap(),
            parse_encryption_key(&key).unwrap(),
        )
    }

    /// The reader variant: invite with `--reader`, then join. The
    /// invitation, custody, and join mechanics are identical — only
    /// the log role differs.
    fn pair_and_join_reader(&self) -> (DeviceId, wyrd_format::DeviceEncryptionKey) {
        let (device, key) = self.stage_pairing();
        command(self.owner_member(vec![
            "invite".into(),
            device.clone(),
            key.clone(),
            self.invitation_file.display().to_string(),
            "--reader".into(),
        ]))
        .unwrap();
        command(self.newcomer_device(vec![
            "join".into(),
            self.invitation_file.display().to_string(),
        ]))
        .unwrap();
        (
            parse_device_id(&device).unwrap(),
            parse_encryption_key(&key).unwrap(),
        )
    }

    /// The owner's `member list` report over its keystore.
    fn owner_list(&self) -> String {
        let engine = Engine::open_keystore(
            self.owner_drive.clone(),
            "owner-pass",
            read_identity(&self.owner_identity).unwrap(),
        )
        .unwrap();
        member_list_report(&engine).unwrap()
    }
}

/// The x-only pubkey a 32-byte secret names.
fn device_id_of(secret: &[u8; 32]) -> DeviceId {
    let keys = nostr::key::Keys::new(nostr::key::SecretKey::from_slice(secret).unwrap());
    DeviceId::from_bytes(*keys.public_key().as_bytes())
}

/// The encryption key a 32-byte secret names.
fn encryption_key_of(secret: &[u8; 32]) -> wyrd_format::DeviceEncryptionKey {
    let keys = nostr::key::Keys::new(nostr::key::SecretKey::from_slice(secret).unwrap());
    wyrd_format::DeviceEncryptionKey::from_bytes(*keys.public_key().as_bytes())
}

#[test]
fn reader_join_round_trip() {
    let pair = Pair::new();
    let (newcomer, _) = pair.pair_and_join_reader();

    // The owner lists the newcomer as a reader, never a member.
    let list = pair.owner_list();
    assert!(
        list.contains(&format!("reader {newcomer}")),
        "owner lists the reader: {list}"
    );
    assert!(
        !list.contains(&format!("member {newcomer}")),
        "reader is not listed as a member: {list}"
    );

    // The reader joins and reopens from custody like a member: the
    // role lives in the log, not in the join mechanics.
    command(pair.newcomer_device(vec!["id".into()])).unwrap();
    command(pair.newcomer_member(vec!["list".into()])).unwrap();

    // Removal ends the reader's participation through the same
    // surface that ends a member's.
    command(pair.owner_member(vec!["remove".into(), newcomer.to_string()])).unwrap();
    let list = pair.owner_list();
    assert!(
        !list.contains(&newcomer.to_string()),
        "removed reader leaves the list: {list}"
    );
}

#[test]
fn pairing_join_round_trip() {
    let pair = Pair::new();
    let owner = device_id_of(&[0x22; 32]);
    let (newcomer, _) = pair.pair_and_join();

    // The owner identifies itself with its registered key (minted
    // at creation, so the test asserts presence, not value).
    command(pair.owner_device(vec!["id".into()])).unwrap();
    let owner_report = device_id_report(
        &Engine::open_keystore(
            pair.owner_drive.clone(),
            "owner-pass",
            read_identity(&pair.owner_identity).unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(
        owner_report.contains(&owner.to_string()),
        "owner identifies itself"
    );
    assert!(
        owner_report.contains("encryption-key ") && !owner_report.contains("unregistered"),
        "owner key is registered at genesis: {owner_report}"
    );

    // The newcomer reopens from member custody: device id resolves
    // and the log projects (genesis only — its own admission arrives
    // with catch-up, so the key reads unregistered). Scoped: the open
    // engine holds the store lock, and the list command below needs
    // the same directory.
    command(pair.newcomer_device(vec!["id".into()])).unwrap();
    let list = {
        let newcomer_engine = Engine::open_keystore(
            pair.newcomer_drive.clone(),
            "newcomer-pass",
            read_identity(&pair.newcomer_identity).unwrap(),
        )
        .unwrap();
        let report = device_id_report(&newcomer_engine).unwrap();
        assert!(
            report.contains(&newcomer.to_string()),
            "newcomer identifies itself"
        );
        assert!(
            report.contains("unregistered"),
            "fresh join holds genesis only: {report}"
        );
        member_list_report(&newcomer_engine).unwrap()
    };

    // Membership reads work over the member keystore.
    command(pair.newcomer_member(vec!["list".into()])).unwrap();
    assert!(
        list.contains(&owner.to_string()),
        "newcomer projects the genesis membership"
    );
    assert_eq!(newcomer, device_id_of(&[0x33; 32]));
}

/// Display mode prints the file-identical material bytes to
/// stdout and writes no file: the same `device` and
/// `encryption-key` lines plus the opt-in `label` line, so a
/// copied or scanned display agrees with the file byte for byte.
/// Re-running reuses the staged key, exactly like file mode.
#[test]
fn pairing_request_stdout_prints_file_identical_bytes() {
    use wyrd_sync::runtime::PairingRequest;
    // Builder pins the exact bytes: two lines, trailing newline.
    // The label shape pins in the file-mode test below.
    let plain = pairing_material_text(&PairingRequest {
        device: device_id_of(&[0x33; 32]),
        encryption_key: encryption_key_of(&[0x33; 32]),
        label: None,
    });
    assert_eq!(plain.lines().count(), 2, "unlabeled material: {plain:?}");
    assert!(plain.ends_with('\n'));
    // The emitter writes those exact bytes to either channel: a
    // future status line rides `println!`, never the payload.
    let mut display = Vec::new();
    emit_pairing_material(&mut display, None, &plain).unwrap();
    assert_eq!(display, plain.as_bytes());
    let dir = TempDir::new();
    let out = dir.0.join("pairing");
    emit_pairing_material(&mut Vec::new(), Some(&out), &plain).unwrap();
    assert_eq!(std::fs::read(&out).unwrap(), plain.as_bytes());
    // Stdout mode stages (or reuses) the key and writes no file.
    let pair = Pair::new();
    assert!(!pair.pairing_file.exists());
    command(pair.newcomer_device(vec!["pairing-request".into()])).unwrap();
    command(pair.newcomer_device(vec!["pairing-request".into()])).unwrap();
    assert!(!pair.pairing_file.exists(), "display mode writes no file");
}

/// The `--qr` flag stages through the same call and writes no
/// file either: with no `out` the code prints to stdout, with
/// one the file stays the offline fallback.
#[test]
fn pairing_request_qr_flag_needs_no_destination() {
    // `--qr` without `out` replaces the text with the code; every
    // other combination keeps the text (or the file). The desktop
    // adapter parses the text channel and never passes `--qr`.
    assert!(show_plain_text(None, false));
    assert!(!show_plain_text(None, true));
    let out = PathBuf::from("/tmp/pairing.txt");
    assert!(show_plain_text(Some(&out), false));
    assert!(show_plain_text(Some(&out), true));
    let pair = Pair::new();
    command(pair.newcomer_device(vec!["pairing-request".into(), "--qr".into()])).unwrap();
    assert!(!pair.pairing_file.exists(), "qr display writes no file");
}

/// The terminal QR carries the exact staged bytes in scannable
/// form: double-density block rows inside a quiet zone, one code
/// per material, stable across renders. Longer material never
/// renders a smaller grid.
#[test]
fn pairing_qr_renders_staged_bytes_as_blocks() {
    let material = pairing_material_text(&wyrd_sync::runtime::PairingRequest {
        device: device_id_of(&[0x33; 32]),
        encryption_key: encryption_key_of(&[0x33; 32]),
        label: None,
    });
    let first = render_pairing_qr(&material).unwrap();
    // Block rows, not hex: the payload is encoded, not printed.
    assert!(first.contains('█'), "dark modules render: {first:?}");
    assert!(first.contains(' '), "light modules render: {first:?}");
    assert!(first.ends_with('\n'));
    let rows: Vec<&str> = first.lines().collect();
    // Rectangular grid: every row the same width.
    let width = rows[0].chars().count();
    assert!(width > 0);
    assert!(rows.iter().all(|row| row.chars().count() == width));
    // Quiet zone: the outer rows and columns stay light so a
    // camera finds the code's edges.
    assert!(rows[0].trim().is_empty(), "top margin: {first:?}");
    assert!(rows[rows.len() - 1].trim().is_empty());
    assert!(rows
        .iter()
        .all(|row| row.starts_with(' ') && row.ends_with(' ')));
    // Deterministic: the same material stages the same code.
    assert_eq!(render_pairing_qr(&material).unwrap(), first);
    // A labeled (longer) material never shrinks the grid.
    let labeled = format!("{material}label Pad\n");
    let labeled_rows = render_pairing_qr(&labeled).unwrap();
    assert!(labeled_rows.lines().count() >= rows.len());
}

/// Pairing material stays the exact two lines unless `--label`
/// names a device: the label rides a third line, display-only, and
/// control characters never reach the file. Old readers that grep
/// the first two lines ignore the third by construction.
#[test]
fn pairing_request_label_is_an_opt_in_third_line() {
    let pair = Pair::new();
    // Default: two lines, no label.
    command(pair.newcomer_device(vec![
        "pairing-request".into(),
        pair.pairing_file.display().to_string(),
    ]))
    .unwrap();
    let plain = fs::read_to_string(&pair.pairing_file).unwrap();
    assert_eq!(plain.lines().count(), 2, "unlabeled material: {plain:?}");
    // Opt-in: a third `label` line with the sanitized name.
    command(pair.newcomer_device(vec![
        "pairing-request".into(),
        pair.pairing_file.display().to_string(),
        "--label".into(),
        "Pad\u{202E}".into(),
    ]))
    .unwrap();
    let labeled = fs::read_to_string(&pair.pairing_file).unwrap();
    let mut lines = labeled.lines();
    assert!(lines.next().unwrap().starts_with("device "));
    assert!(lines.next().unwrap().starts_with("encryption-key "));
    assert_eq!(
        lines.next(),
        Some("label Pad"),
        "bidi override stripped: {labeled:?}"
    );
    assert_eq!(lines.next(), None);
    // A label with no visible text refuses instead of writing a
    // blank name.
    let err = command(pair.newcomer_device(vec![
        "pairing-request".into(),
        pair.pairing_file.display().to_string(),
        "--label".into(),
        "\u{202A}".into(),
    ]))
    .unwrap_err();
    assert!(
        format!("{err:?}").contains("visible text"),
        "blank label refuses as usage: {err:?}"
    );
}

#[test]
fn join_without_pairing_refuses() {
    let pair = Pair::new();
    // An invitation file must exist to reach the pairing check, so
    // pair first on a throwaway dir, then join a fresh dir without
    // staging.
    pair.pair_and_join();
    let fresh = pair._temp.0.join("fresh-drive");
    let error = command(vec![
        "device".into(),
        fresh.display().to_string(),
        "--identity-file".into(),
        pair.newcomer_identity.display().to_string(),
        "--passphrase-file".into(),
        pair.newcomer_passphrase.display().to_string(),
        "join".into(),
        pair.invitation_file.display().to_string(),
    ])
    .unwrap_err();
    assert!(
        matches!(error, CliError::Engine(EngineError::MissingPairingSecret)),
        "join without pairing names the missing stage: {error:?}"
    );
}

#[test]
fn tampered_invitation_fails_closed() {
    let pair = Pair::new();
    pair.pair_and_join();
    // Truncation never decodes.
    let truncated = pair._temp.0.join("truncated-invitation");
    let bytes = fs::read(&pair.invitation_file).unwrap();
    fs::write(&truncated, &bytes[..10]).unwrap();
    assert!(
        command(pair.newcomer_device(vec!["join".into(), truncated.display().to_string(),]))
            .is_err(),
        "truncated invitation refuses"
    );
    // A flipped ciphertext byte decodes but never opens.
    let flipped = pair._temp.0.join("flipped-invitation");
    let mut forged = bytes.clone();
    let last = forged.len() - 1;
    forged[last] ^= 0x01;
    fs::write(&flipped, &forged).unwrap();
    assert!(
        command(pair.newcomer_device(vec!["join".into(), flipped.display().to_string(),])).is_err(),
        "forged invitation refuses"
    );
}

#[test]
fn non_owner_invite_refuses() {
    let pair = Pair::new();
    pair.pair_and_join();
    // The newcomer holds genesis only: it is no owner anywhere, so
    // its invite authors nothing.
    let third = device_id_of(&[0x44; 32]);
    let third_key = encryption_key_of(&[0x44; 32]);
    let out = pair._temp.0.join("third-invitation");
    let error = command(pair.newcomer_member(vec![
        "invite".into(),
        third.to_string(),
        third_key.to_string(),
        out.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Engine(EngineError::NotOwner)),
        "member invite is owner-enforced by the engine: {error:?}"
    );
    assert!(!out.exists(), "a refused invite writes no file");
}

#[test]
fn non_owner_reissue_refuses() {
    let pair = Pair::new();
    pair.pair_and_join();
    // The newcomer holds genesis only: it is no owner anywhere, so
    // its reissue authors nothing — the engine owns the policy.
    let third = device_id_of(&[0x44; 32]);
    let out = pair._temp.0.join("newcomer-reissue");
    let error = command(pair.newcomer_member(vec![
        "reissue".into(),
        third.to_string(),
        out.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Engine(EngineError::NotOwner)),
        "member reissue is owner-enforced by the engine: {error:?}"
    );
    assert!(!out.exists(), "a refused reissue writes no file");
}

/// Deliberate replacement for `double_invite_refuses` (child 2):
/// rerunning invite for an admitted device resumes its catch-up
/// instead of failing — the second invite succeeds with a reissued
/// invitation and authors no duplicate admission.
#[test]
fn double_invite_resumes_instead_of_refusing() {
    let pair = Pair::new();
    let (newcomer, newcomer_key) = pair.pair_and_join();
    let epoch = pair.owner_tip_epoch();
    let out = pair._temp.0.join("second-invitation");
    command(pair.owner_member(vec![
        "invite".into(),
        newcomer.to_string(),
        newcomer_key.to_string(),
        out.display().to_string(),
    ]))
    .unwrap();
    assert!(
        out.is_file(),
        "rerun reissues the invitation for the admitted device"
    );
    assert_eq!(
        pair.owner_tip_epoch(),
        epoch,
        "rerun resumes obligations; it never authors a second admission"
    );
}

#[test]
fn invite_to_existing_destination_refuses_before_committing() {
    let pair = Pair::new();
    let (device, key) = pair.stage_pairing();
    fs::write(&pair.invitation_file, b"occupied").unwrap();
    let error = command(pair.owner_member(vec![
        "invite".into(),
        device,
        key,
        pair.invitation_file.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Usage(_)),
        "existing destination is refused, not overwritten: {error:?}"
    );
    assert_eq!(
        pair.owner_tip_epoch(),
        1,
        "no transition commits when the destination is refused"
    );
}

#[test]
fn invite_to_missing_parent_refuses_before_committing() {
    let pair = Pair::new();
    let (device, key) = pair.stage_pairing();
    let out = pair._temp.0.join("no-such-dir").join("invitation");
    let error = command(pair.owner_member(vec![
        "invite".into(),
        device,
        key,
        out.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Usage(_)),
        "uncreatable destination fails before any commit: {error:?}"
    );
    assert!(!out.exists(), "no claim file left behind");
    assert_eq!(
        pair.owner_tip_epoch(),
        1,
        "no transition commits when the destination is uncreatable"
    );
}

#[test]
fn reissue_recovers_lost_invitation_through_the_surface() {
    let pair = Pair::new();
    let (device, key) = pair.stage_pairing();
    // Invite, then lose the file: the admission stands with no
    // published invitation, like a death between commit and write.
    command(pair.owner_member(vec![
        "invite".into(),
        device.clone(),
        key,
        pair.invitation_file.display().to_string(),
    ]))
    .unwrap();
    fs::remove_file(&pair.invitation_file).unwrap();
    // Reissue to a fresh path and join from it: recovery without
    // re-admission.
    let reissued = pair._temp.0.join("reissued-invitation");
    command(pair.owner_member(vec![
        "reissue".into(),
        device,
        reissued.display().to_string(),
    ]))
    .unwrap();
    command(pair.newcomer_device(vec!["join".into(), reissued.display().to_string()])).unwrap();
    // Membership reads work over the recovered join.
    command(pair.newcomer_member(vec!["list".into()])).unwrap();
    // Nothing to reissue for a stranger, and no silent overwrite of
    // an existing destination.
    let stranger = device_id_of(&[0x44; 32]);
    let error = command(pair.owner_member(vec![
        "reissue".into(),
        stranger.to_string(),
        reissued.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Usage(_)),
        "existing destination refuses before any lookup: {error:?}"
    );
    let elsewhere = pair._temp.0.join("elsewhere-invitation");
    let error = command(pair.owner_member(vec![
        "reissue".into(),
        stranger.to_string(),
        elsewhere.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Engine(EngineError::NotMember)),
        "unknown device has no invitation: {error:?}"
    );
}

/// The whole flow completes with no relay configured anywhere:
/// pairing, invite, and join take no relay flags because the
/// invitation is a file handed over out of band (OD-13-A, option
/// A) — this pins the executable form of that decision rather
/// than asserting the absence of a flag.
#[test]
fn join_completes_with_no_relay_configured() {
    let pair = Pair::new();
    let (newcomer, _) = pair.pair_and_join();
    // The newcomer reopens from member custody and reads the
    // membership it joined: no transport was ever involved.
    command(pair.newcomer_device(vec!["id".into()])).unwrap();
    command(pair.newcomer_member(vec!["list".into()])).unwrap();
    assert!(
        pair.owner_list().contains(&newcomer.to_string()),
        "owner lists the newcomer admitted with no relay in the loop"
    );
}

/// The join confirmation states the superseded-epoch boundary at
/// the moment of joining (OD-13-B, option B): pre-admission
/// history may not be reachable, the admission covers the live
/// chain only, and catch-up arrives on sync — never a promise of
/// completeness.
#[test]
fn join_confirmation_states_the_superseded_epoch_boundary() {
    let pair = Pair::new();
    pair.pair_and_join();
    let engine = Engine::open_keystore(
        pair.newcomer_drive.clone(),
        "newcomer-pass",
        read_identity(&pair.newcomer_identity).unwrap(),
    )
    .unwrap();
    let screen = join_confirmation_report(&engine);
    for needle in [
        "may not be reachable",
        "live chain only",
        "never promised at join",
        "next mounted sync",
    ] {
        assert!(
            screen.contains(needle),
            "confirmation states the boundary ({needle}): {screen}"
        );
    }
    assert!(
        !screen.to_lowercase().contains("complete")
            && !screen.to_lowercase().contains("up to date")
            && !screen.to_lowercase().contains("in sync"),
        "confirmation never promises completeness: {screen}"
    );
    // The dispatch prints exactly these bytes: the wiring is
    // pinned, not just its exit status.
    let epoch = engine
        .membership_log()
        .known_state()
        .map(|tip| tip.epoch)
        .unwrap_or(0);
    assert_eq!(
        screen,
        wyrd_core::invitation_surface::render_join_confirmation(
            &engine.device(),
            &engine.drive(),
            epoch
        ),
        "CLI dispatches the surface wording unchanged"
    );
}

/// The issue's `join_reports_the_admission_walk_rather_than_silence`
/// under its literal name: a drive with real snapshot history
/// reports the admission walk rather than silence. Under the
/// re-baselined mechanism (bounded catch-up fill, not one
/// proportional commit) the walk surfaces invite-side — the
/// invite commits the fill and the owner's status names the
/// pending count for the newcomer instead of showing nothing in
/// progress.
#[test]
fn join_reports_the_admission_walk_rather_than_silence() {
    use wyrd_format::{Entry, FsObjectStore, ObjectKind, ObjectStore, Tree};
    let pair = Pair::new();
    // Two snapshots of history before the newcomer exists.
    {
        let mut engine = Engine::open_keystore(
            pair.owner_drive.clone(),
            "owner-pass",
            read_identity(&pair.owner_identity).unwrap(),
        )
        .unwrap();
        let mut store = FsObjectStore::open(pair.owner_drive.clone()).unwrap();
        for (name, bytes) in [
            ("first.txt", b"first".as_slice()),
            ("second.txt", b"second".as_slice()),
        ] {
            let chunk = store.insert(ObjectKind::Chunk, bytes).unwrap();
            let entry = Entry::file(name, bytes.len() as u64, false, vec![chunk]).unwrap();
            let tree = Tree::from_entries(vec![entry])
                .unwrap()
                .insert_into(&mut store)
                .unwrap();
            engine.author_snapshot(&store, tree).unwrap();
        }
    }
    let (device, key) = pair.stage_pairing();
    command(pair.owner_member(vec![
        "invite".into(),
        device.clone(),
        key,
        pair.invitation_file.display().to_string(),
    ]))
    .unwrap();
    let newcomer = parse_device_id(&device).unwrap();
    let status = {
        let engine = Engine::open_keystore(
            pair.owner_drive.clone(),
            "owner-pass",
            read_identity(&pair.owner_identity).unwrap(),
        )
        .unwrap();
        member_status_report(&engine).unwrap()
    };
    assert!(
        status.contains(&format!("announcements pending for {newcomer}: "))
            && !status.contains(&format!("announcements pending for {newcomer}: 0")),
        "the walk is visible as the newcomer's pending catch-up: {status}"
    );
    // The invitation the walk filled opens: the fill was real work,
    // not a count printed beside an empty file.
    command(pair.newcomer_device(vec![
        "join".into(),
        pair.invitation_file.display().to_string(),
    ]))
    .unwrap();
}

/// A removed device returns only under a fresh identity: the
/// re-invite of the retired identity refuses with `RetiredDevice`
/// (the early refusal stays reachable), and the refusal itself
/// names the remedy.
#[test]
fn join_states_that_a_removed_device_returns_only_under_a_fresh_identity() {
    let pair = Pair::new();
    let (newcomer, newcomer_key) = pair.pair_and_join();
    command(pair.owner_member(vec!["remove".into(), newcomer.to_string()])).unwrap();
    let out = pair._temp.0.join("re-invitation-after-removal");
    let error = command(pair.owner_member(vec![
        "invite".into(),
        newcomer.to_string(),
        newcomer_key.to_string(),
        out.display().to_string(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Engine(EngineError::RetiredDevice)),
        "retired identity is refused, not re-admitted: {error:?}"
    );
    assert!(
        format!("{error}").contains("use a new device identity"),
        "the refusal names the remedy: {error}"
    );
    assert!(!out.exists(), "a refused invite writes no file");
}

/// Invitation recovery is reissue, not re-invite: after the file
/// is lost the admission stands, `reissue` recovers the join, and
/// a re-invite rerun resumes the same admission (no second
/// transition) with a reissued file.
#[test]
fn invitation_recovery_is_reissue_not_reinvite() {
    let pair = Pair::new();
    let (device, key) = pair.stage_pairing();
    command(pair.owner_member(vec![
        "invite".into(),
        device.clone(),
        key.clone(),
        pair.invitation_file.display().to_string(),
    ]))
    .unwrap();
    let epoch = pair.owner_tip_epoch();
    // Lose the invitation file: the admission stands with no
    // published invitation.
    fs::remove_file(&pair.invitation_file).unwrap();
    // Reissue recovers the join without a second admission.
    let reissued = pair._temp.0.join("reissued-invitation");
    command(pair.owner_member(vec![
        "reissue".into(),
        device.clone(),
        reissued.display().to_string(),
    ]))
    .unwrap();
    command(pair.newcomer_device(vec!["join".into(), reissued.display().to_string()])).unwrap();
    // And a re-invite rerun resumes the same admission rather than
    // authoring a duplicate — recovery either way, admission once.
    let rerun = pair._temp.0.join("rerun-invitation");
    command(pair.owner_member(vec![
        "invite".into(),
        device,
        key,
        rerun.display().to_string(),
    ]))
    .unwrap();
    assert_eq!(
        pair.owner_tip_epoch(),
        epoch,
        "recovery never authors a second admission"
    );
    assert!(
        rerun.is_file(),
        "rerun reissues the file for the joined device"
    );
}

/// The five hex parsers share one decode helper; their usage
/// messages are the user-facing contract, so pin each message
/// against both failure modes (undecodable input, wrong length).
/// The help contract covers `--help` pages only and would not
/// catch silent drift here.
#[test]
fn hex_parsers_reject_malformed_input_with_stable_messages() {
    fn assert_usage<T: std::fmt::Debug>(result: Result<T, CliError>, message: &str) {
        let error = result.unwrap_err();
        assert!(
            matches!(&error, CliError::Usage(actual) if actual == message),
            "malformed hex is refused with the stable usage message: {error:?}"
        );
    }
    for bad in ["not-hex", "ab"] {
        assert_usage(
            parse_device_id(bad),
            "device must be 64 hex characters naming an x-only pubkey",
        );
        assert_usage(
            parse_snapshot_id(bad),
            "snapshot must be 64 hex characters naming a snapshot id",
        );
        assert_usage(
            parse_content_id(bad),
            "content must be 64 hex characters naming a content id",
        );
        assert_usage(
            parse_transition_id(bad),
            "transition must be 64 hex characters naming a transition id",
        );
        assert_usage(
            parse_encryption_key(bad),
            "encryption key must be 64 hex characters naming an x-only pubkey",
        );
    }
}

/// `device keys` shows what this device holds plus the honest copy:
/// the device id, the registered key, the held secrets, where the
/// secrets live, that the device key cannot be rotated, and the
/// owner-mediated replacement sequence. Owner and joined newcomer
/// both render; the newcomer's admission arrives with catch-up, so
/// its key is registered owner-side after join.
#[test]
fn keys_panel_shows_device_key_and_storage_copy() {
    let pair = Pair::new();
    let report = device_keys_report(
        &Engine::open_keystore(
            pair.owner_drive.clone(),
            "owner-pass",
            read_identity(&pair.owner_identity).unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(
        report.contains("passphrase"),
        "names the wrapping: {report}"
    );
    assert!(
        report.contains("files on this device"),
        "names the place: {report}"
    );
    assert!(
        report.contains("cannot be rotated"),
        "states the boundary: {report}"
    );
    assert!(
        report.contains("member remove"),
        "names the owner command: {report}"
    );
    assert!(
        report.contains("no remedy"),
        "lost passphrase has no remedy: {report}"
    );
    for banned in [
        "keychain",
        "Secure Enclave",
        "TPM",
        "hardware-backed",
        "encrypted by the OS",
        "root recovery",
    ] {
        assert!(
            !report.contains(banned),
            "no unkept promise ({banned}): {report}"
        );
    }

    let (device, key) = pair.pair_and_join();
    command(pair.newcomer_device(vec!["keys".into()])).unwrap();
    let newcomer_report = device_keys_report(
        &Engine::open_keystore(
            pair.newcomer_drive.clone(),
            "newcomer-pass",
            read_identity(&pair.newcomer_identity).unwrap(),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(
        newcomer_report.contains(&device.to_string()),
        "newcomer panel names its device: {newcomer_report}"
    );
    // The newcomer's own log learns its admission through intake, so
    // its local tip may not register it yet — `unregistered` is the
    // honest local state, exactly as `device id` reports it.
    assert!(
        newcomer_report.contains("encryption-key unregistered"),
        "newcomer panel is honest about its local tip: {newcomer_report}"
    );
    let owner_engine = Engine::open_keystore(
        pair.owner_drive.clone(),
        "owner-pass",
        read_identity(&pair.owner_identity).unwrap(),
    )
    .unwrap();
    let tip = owner_engine
        .membership_log()
        .known_state()
        .expect("owner tip");
    assert_eq!(
        owner_engine
            .membership_log()
            .state_of(&tip.transition_id)
            .and_then(|state| state.encryption_key_of(&device).copied()),
        Some(key),
        "owner-side log registers the newcomer's key"
    );
}

/// The unlock notice precedes the KDF-backed open: the notice bytes
/// reach the error sink before `open_keystore` runs its blocking
/// derivation, so the silence during derivation reads as work. The
/// derivation itself runs inside the open, never in the surface.
#[test]
fn unlock_shows_progress_before_the_kdf_returns() {
    let pair = Pair::new();
    let mut err = Vec::new();
    let engine = crate::commands::device::open_with_notice(
        pair.owner_drive.clone(),
        "owner-pass",
        read_identity(&pair.owner_identity).unwrap(),
        &mut err,
    )
    .unwrap();
    assert_eq!(
        String::from_utf8(err).unwrap(),
        wyrd_core::key_surface::render_unlock_notice(),
        "the notice is the whole pre-open output"
    );
    assert!(
        engine.membership_log().known_state().is_some(),
        "the noticed open still opens"
    );
}

/// The keys surface reimplements no credential rule: `device.rs`
/// opens through the existing keystore entry point and hardens
/// nothing itself. A group-readable passphrase file refuses with
/// the credential error on the keys path exactly as on every other
/// subcommand.
#[test]
fn credential_rules_are_not_reimplemented_by_the_surface() {
    let source = include_str!("commands/device.rs");
    for marker in ["O_NOFOLLOW", "O_CLOEXEC", "0o077", "MetadataExt", "mode()"] {
        assert!(
            !source.contains(marker),
            "the device runner hardens nothing itself ({marker})"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let pair = Pair::new();
        std::fs::set_permissions(
            &pair.owner_passphrase,
            std::fs::Permissions::from_mode(0o644),
        )
        .unwrap();
        let error = command(pair.owner_device(vec!["keys".into()])).unwrap_err();
        // Through the loader boundary the shared rule reports in
        // the taxonomy vocabulary: the keys path reimplements
        // nothing and names the same hardening reason as every
        // other subcommand.
        let CliError::Usage(detail) = &error else {
            panic!("insecure passphrase refuses on the keys path: {error:?}");
        };
        assert!(
            detail.contains("must not be accessible by group or other users"),
            "the keys path reports the shared hardening rule: {error:?}"
        );
    }
}

#[test]
fn join_with_malformed_pin_refuses_as_usage_before_reading() {
    let pair = Pair::new();
    // A malformed pin with a missing invitation file: usage wins
    // over the unreadable file, pinning the parse-before-read
    // ordering — pins refuse as usage however corrupt the file is.
    let missing = pair._temp.0.join("no-such-invitation");
    let error = command(pair.newcomer_device(vec![
        "join".into(),
        missing.display().to_string(),
        "--expected-owner".into(),
        "not-hex".into(),
    ]))
    .unwrap_err();
    assert!(
        matches!(error, CliError::Usage(_)),
        "a malformed pin refuses as usage, not as a file error: {error:?}"
    );
}
