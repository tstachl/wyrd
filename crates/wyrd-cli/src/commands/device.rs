//! The `device` command plus the shared hex parsers and identity
//! reports. Owns the device runner, the bounded reader, and the
//! `parse_*` helpers used across member/snapshot/device; the
//! dispatcher in `lib.rs` calls in.

use crate::args::DeviceAction;
use crate::CliError;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use wyrd_format::{DeviceEncryptionKey, DeviceId, DriveId, SnapshotId, TransitionId};
use wyrd_sync::control::SealedBootstrap;
use wyrd_sync::keys::DeviceIdentitySecret;
use wyrd_sync::runtime::{Engine, JoinExpectation};
/// The public pairing material text: the exact bytes the file
/// holds and stdout mode prints — the `device` and
/// `encryption-key` lines plus the opt-in `label` line. Old
/// readers that grep the first two lines ignore the third by
/// construction; the shape pins in `tests_device`.
pub(crate) fn pairing_material_text(pairing: &wyrd_sync::runtime::PairingRequest) -> String {
    let mut material = format!(
        "device {}\nencryption-key {}\n",
        pairing.device, pairing.encryption_key
    );
    if let Some(name) = &pairing.label {
        use std::fmt::Write as _;
        let _ = writeln!(material, "label {name}");
    }
    material
}

/// Write the staging result: the material to `out`, or the exact
/// same bytes to `writer` in display mode. Split for test — the
/// byte contract pins on the writer, never on captured process
/// output, so a future status line cannot silently pollute the
/// display payload. Public material only, either channel.
pub(crate) fn emit_pairing_material<W: std::io::Write>(
    writer: &mut W,
    out: Option<&PathBuf>,
    material: &str,
) -> Result<(), CliError> {
    match out {
        None => {
            std::io::Write::write_all(writer, material.as_bytes()).map_err(|source| CliError::Io {
                path: PathBuf::from("<stdout>"),
                source,
            })
        }
        Some(path) => fs::write(path, material).map_err(|source| CliError::Io {
            path: path.clone(),
            source,
        }),
    }
}

/// Display selection: `--qr` without `out` replaces the plain
/// text with the code; every other combination keeps the text
/// (or the file). Pinned — the desktop adapter parses the text
/// channel and never passes `--qr`, so the code never shares
/// the machine-read bytes.
pub(crate) fn show_plain_text(out: Option<&PathBuf>, qr: bool) -> bool {
    !(qr && out.is_none())
}

/// Render staged pairing material as a terminal QR: auto
/// version, M tolerance, double-density block rows inside a
/// four-module quiet zone, for a camera to scan off the screen.
/// The payload is the raw material text — the same bytes the file
/// holds — so the code and the copy path cannot disagree. Pure
/// over the module grid; the shape pins in `tests_device`.
pub(crate) fn render_pairing_qr(material: &str) -> Result<String, CliError> {
    use qrcode::{Color, EcLevel, QrCode};
    const MARGIN: usize = 4;
    let code = QrCode::with_error_correction_level(material, EcLevel::M).map_err(|source| {
        CliError::Usage(format!(
            "pairing material does not fit a QR code: {source:?}"
        ))
    })?;
    let width = code.width();
    let dark = |x: usize, y: usize| -> bool {
        x >= MARGIN
            && y >= MARGIN
            && x < MARGIN + width
            && y < MARGIN + width
            && code[(x - MARGIN, y - MARGIN)] == Color::Dark
    };
    let mut out = String::new();
    let mut y = 0;
    while y < width + 2 * MARGIN {
        for x in 0..width + 2 * MARGIN {
            let top = dark(x, y);
            let bottom = dark(x, y + 1);
            out.push(match (top, bottom) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        out.push('\n');
        y += 2;
    }
    Ok(out)
}

/// Pair this device with a drive over the keystore: identify it,
/// stage pairing material, or join from a sealed invitation. Like
/// `member`, everything here is offline — files in, files out.
pub(crate) fn device(
    drive_dir: PathBuf,
    action: DeviceAction,
    passphrase: &str,
    identity: DeviceIdentitySecret,
) -> Result<(), CliError> {
    device_with_control(
        drive_dir,
        action,
        passphrase,
        identity,
        Some(&super::drive::ManagedServiceControl),
        None,
        None,
    )
}

/// Run one `device` action, stopping the managed owner around the
/// pairing export so the keystore can open against a served drive.
/// Reads and the join (a fresh directory, never a served store)
/// never stop anything. `registry` is the test seam for the
/// stop-target resolver; production passes `None`.
pub(crate) fn device_with_control(
    drive_dir: PathBuf,
    action: DeviceAction,
    passphrase: &str,
    identity: DeviceIdentitySecret,
    control: Option<&dyn super::drive::DeleteServiceControl>,
    registry: Option<PathBuf>,
    service_definition: Option<PathBuf>,
) -> Result<(), CliError> {
    match action {
        DeviceAction::PairingRequest { out, label, qr } => {
            super::drive::with_managed_owner_stopped(
                &drive_dir,
                registry,
                service_definition,
                control,
                || {
                    let pairing = Engine::pairing_request(&drive_dir, passphrase, &identity)?;
                    let label = match label.as_deref() {
                        None => None,
                        Some(raw) => {
                            let clean = wyrd_sync::runtime::sanitize_device_label(raw);
                            if clean.is_empty() {
                                return Err(CliError::Usage(
                                    "label sanitizes to empty: name needs visible text".to_string(),
                                ));
                            }
                            Some(clean)
                        }
                    };
                    // The label rides the struct the rest of the pairing
                    // flow consumes: the file's third line below renders
                    // it, so the material's typed shape and its text
                    // cannot disagree about what was named.
                    let mut pairing = pairing;
                    pairing.label = label.clone();
                    let material = pairing_material_text(&pairing);
                    // Render first: a QR failure refuses before any
                    // file is written, so a failed display never
                    // leaves a half-finished pairing behind. (The
                    // bounded material always fits EC-M; the
                    // ordering is for the day the shape widens.)
                    let code = if qr {
                        Some(render_pairing_qr(&material)?)
                    } else {
                        None
                    };
                    if show_plain_text(out.as_ref(), qr) {
                        emit_pairing_material(
                            &mut std::io::stdout().lock(),
                            out.as_ref(),
                            &material,
                        )?;
                    }
                    if let Some(path) = &out {
                        println!(
                            "pairing material for {} -> {}",
                            pairing.device,
                            path.display()
                        );
                    }
                    // Display mode renders the code on its own where
                    // it replaced the text, or after the file line
                    // where the file stays the offline fallback.
                    if let Some(code) = code {
                        print!("{code}");
                    }
                    Ok(())
                },
            )
        }
        DeviceAction::Id => {
            let engine = Engine::open_keystore(drive_dir, passphrase, identity)?;
            print!("{}", device_id_report(&engine)?);
            Ok(())
        }
        DeviceAction::Keys => {
            // The unlock notice is the observable unlocking state:
            // the keystore derivation is expensive and reports no
            // progress of its own, so silence without the notice
            // reads as a hang. The surface owns the words; the open
            // owns the derivation.
            let mut err = std::io::stderr();
            let engine = open_with_notice(drive_dir, passphrase, identity, &mut err)?;
            print!("{}", device_keys_report(&engine)?);
            Ok(())
        }
        DeviceAction::Join {
            invitation,
            expected_owner,
            expected_drive,
            expected_genesis,
        } => {
            // Pins parse before the invitation is read: a malformed
            // pin refuses as usage however corrupt the file is.
            let expected = join_expectation(expected_owner, expected_drive, expected_genesis)?;
            let bytes = read_bounded(&invitation, MAX_INVITATION_BYTES)?;
            let sealed = SealedBootstrap::decode(&bytes).map_err(|_| CliError::InvitationFormat)?;
            let engine =
                Engine::join_with_expectation(drive_dir, passphrase, identity, &sealed, &expected)?;
            print!("{}", join_confirmation_report(&engine));
            Ok(())
        }
    }
}

/// Render the join confirmation for the `join` action: the surface
/// wording over this engine's device, drive, and tip epoch. Split
/// from the dispatch so tests pin the wiring's bytes, not just its
/// exit status. The epoch is the admission the newcomer joined at
/// (genesis plus its invitation grant is what join commits); the
/// boundary and catch-up sentences ride below the legacy headline.
pub(crate) fn join_confirmation_report(engine: &Engine) -> String {
    let epoch = engine
        .membership_log()
        .known_state()
        .map(|tip| tip.epoch)
        .unwrap_or(0);
    wyrd_core::invitation_surface::render_join_confirmation(
        &engine.device(),
        &engine.drive(),
        epoch,
    )
}

/// Build the out-of-band join expectation from the optional
/// `--expected-*` pins. Absent flags are not checked; every supplied
/// value must parse as 64 hex characters or the join refuses as
/// usage before reading the invitation.
pub(crate) fn join_expectation(
    owner: Option<String>,
    drive: Option<String>,
    genesis: Option<String>,
) -> Result<JoinExpectation, CliError> {
    Ok(JoinExpectation {
        owner: owner.map(|hex| parse_device_id(&hex)).transpose()?,
        drive: drive.map(|hex| parse_drive_id(&hex)).transpose()?,
        genesis: genesis.map(|hex| parse_transition_id(&hex)).transpose()?,
    })
}

/// Read a bounded non-credential input file. Invitation bytes are
/// sealed, not secret, so no ownership hardening applies — but an
/// unbounded read lets a corrupt file exhaust memory before decode
/// refuses it.
fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>, CliError> {
    let mut file = fs::File::open(path).map_err(|source| CliError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let mut bytes = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|source| CliError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() > max {
        return Err(CliError::InvitationTooLarge);
    }
    Ok(bytes)
}

/// The sealed invitation bound: genesis plus one wrapped capability.
/// Kilobytes in practice; a megabyte leaves headroom no honest
/// inviter approaches.
const MAX_INVITATION_BYTES: usize = 1024 * 1024;

/// This device's id plus the encryption key the membership state
/// registers for it. `unregistered` is honest, not an error: a fresh
/// join holds genesis only, and its own admission arrives with the
/// catch-up set. Built as a string so tests assert the rendering
/// without capturing stdout.
pub(crate) fn device_id_report(engine: &Engine) -> Result<String, CliError> {
    let device = engine.device();
    let log = engine.membership_log();
    let registered = log
        .known_state()
        .and_then(|tip| log.state_of(&tip.transition_id))
        .and_then(|state| state.encryption_key_of(&device).copied());
    Ok(match registered {
        Some(key) => format!("device {device}\nencryption-key {key}\n"),
        None => format!("device {device}\nencryption-key unregistered\n"),
    })
}

/// What keys this device holds: its id, the registered encryption
/// key, and the held epoch secrets — plus where the secrets live,
/// that the device key cannot be rotated, and the owner-mediated
/// replacement sequence. Reads the canonical tip and the held
/// epochs; authors nothing. Built as a string so tests assert the
/// rendering without capturing stdout.
pub(crate) fn device_keys_report(engine: &Engine) -> Result<String, CliError> {
    let device = engine.device();
    let log = engine.membership_log();
    let registered = log
        .known_state()
        .and_then(|tip| log.state_of(&tip.transition_id))
        .and_then(|state| state.encryption_key_of(&device).copied());
    let held = engine.held_epochs().map_err(CliError::Engine)?;
    Ok(wyrd_core::key_surface::render_key_report(
        &device,
        registered.as_ref(),
        &held,
    ))
}

/// Open the keystore with the unlock notice written first: the
/// Argon2id derivation is expensive and reports no progress, so the
/// notice is the observable unlocking state before the blocking
/// call. Takes the error sink so tests assert the ordering without
/// capturing stderr.
pub(crate) fn open_with_notice(
    drive_dir: PathBuf,
    passphrase: &str,
    identity: DeviceIdentitySecret,
    err: &mut dyn std::io::Write,
) -> Result<Engine, CliError> {
    err.write_all(wyrd_core::key_surface::render_unlock_notice().as_bytes())
        .map_err(|source| CliError::Io {
            // A closed stderr is a sink failure, not a drive failure:
            // the placeholder keeps it from reading as a drive open
            // error.
            path: "<stderr>".into(),
            source,
        })?;
    Ok(Engine::open_keystore(drive_dir, passphrase, identity)?)
}

/// Decode 64 hex characters into 32 bytes, or fail with the
/// caller's usage message. The five `parse_*` wrappers below share
/// this shape; only the target type and the message differ.
fn parse_32_byte_hex(hex: &str, usage: &str) -> Result<[u8; 32], CliError> {
    hex::decode(hex.trim())
        .ok()
        .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
        .ok_or_else(|| CliError::Usage(usage.into()))
}

/// Parse a device identity from 64 hex characters (x-only pubkey).
pub(crate) fn parse_device_id(hex: &str) -> Result<DeviceId, CliError> {
    Ok(DeviceId::from_bytes(parse_32_byte_hex(
        hex,
        "device must be 64 hex characters naming an x-only pubkey",
    )?))
}

/// Parse a snapshot id from 64 hex characters (the merge sources
/// named by `snapshot merge --head`).
pub(crate) fn parse_snapshot_id(hex: &str) -> Result<SnapshotId, CliError> {
    Ok(SnapshotId::from_bytes(parse_32_byte_hex(
        hex,
        "snapshot must be 64 hex characters naming a snapshot id",
    )?))
}

/// Parse a content id from 64 hex characters (the `--content`
/// escape hatch for grafting bytes whose path is unknown).
pub(crate) fn parse_content_id(hex: &str) -> Result<wyrd_format::ContentId, CliError> {
    Ok(wyrd_format::ContentId::from_bytes(parse_32_byte_hex(
        hex,
        "content must be 64 hex characters naming a content id",
    )?))
}

/// Parse a membership transition id from 64 hex characters (the
/// winner and voided siblings named by `member resolve`).
pub(crate) fn parse_transition_id(hex: &str) -> Result<TransitionId, CliError> {
    Ok(TransitionId::from_bytes(parse_32_byte_hex(
        hex,
        "transition must be 64 hex characters naming a transition id",
    )?))
}

/// Parse a drive id from 64 hex characters (the drive being joined,
/// for the `--expected-drive` pin).
pub(crate) fn parse_drive_id(hex: &str) -> Result<DriveId, CliError> {
    Ok(DriveId::from_bytes(parse_32_byte_hex(
        hex,
        "drive must be 64 hex characters naming a drive id",
    )?))
}

/// Parse a device encryption key from 64 hex characters (x-only
/// pubkey, from the newcomer's pairing-request output).
pub(crate) fn parse_encryption_key(hex: &str) -> Result<DeviceEncryptionKey, CliError> {
    Ok(DeviceEncryptionKey::from_bytes(parse_32_byte_hex(
        hex,
        "encryption key must be 64 hex characters naming an x-only pubkey",
    )?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const DRIVE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const GENESIS: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";

    #[test]
    fn join_expectation_all_absent_checks_nothing() {
        let expected = join_expectation(None, None, None).unwrap();
        assert_eq!(expected, JoinExpectation::none());
    }

    #[test]
    fn join_expectation_all_pins_parse() {
        let expected = join_expectation(
            Some(OWNER.to_string()),
            Some(DRIVE.to_string()),
            Some(GENESIS.to_string()),
        )
        .unwrap();
        assert!(expected.owner.is_some());
        assert!(expected.drive.is_some());
        assert!(expected.genesis.is_some());
    }

    #[test]
    fn join_expectation_partial_pins_hold_the_rest_unchecked() {
        let expected = join_expectation(Some(OWNER.to_string()), None, None).unwrap();
        assert!(expected.owner.is_some());
        assert!(expected.drive.is_none());
        assert!(expected.genesis.is_none());
    }

    #[test]
    fn join_expectation_bad_hex_refuses_as_usage() {
        for (owner, drive, genesis) in [
            (Some("not-hex".to_string()), None, None),
            (None, Some("zz".to_string()), None),
            (None, None, Some("abc".to_string())),
        ] {
            assert!(
                matches!(
                    join_expectation(owner, drive, genesis),
                    Err(CliError::Usage(_))
                ),
                "a malformed pin refuses before reading the invitation"
            );
        }
    }
}
