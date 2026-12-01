# Linux desktop UI testing (Tart + Omarchy golden)

Linux UI legs run on Tart, on the same Mac host as the macOS legs — not on
Incus. The stock Cirrus Linux images (`ubuntu`/`debian`/`fedora`) are
headless server images, so the Linux golden is Omarchy (Arch + Hyprland):
a real Wayland desktop with autologin, SSH, and AT-SPI on the session bus.

## Golden image (one-time per rebuild)

The golden is local-only (`wyrd-linux-golden`), never pushed. Build it
from the pinned base digest, never `latest` (Omarchy rebuilds weekly):

```sh
tart clone ghcr.io/cirruslabs/omarchy@sha256:25ea6edc3b55ffdc01324b30ad94d356709636839fe3a429b99df4a0b65f5293 wyrd-linux-golden
tart set wyrd-linux-golden --disk-size 50
tart run --no-graphics wyrd-linux-golden
```

First boot provisions the `admin` account (password `admin`) and takes
~10 minutes; SSH fails cleanly until it finishes. Then provision the
leg baseline from the repo root:

```sh
WYRD_LINUX_BASE=ghcr.io/cirruslabs/omarchy@sha256:25eaed... \
  ./tests/linux/ssh.sh wyrd-linux-golden ./tests/linux/provision-golden.sh
```

The provisioner ends with `sync`: Tart stop does not cleanly shut the
guest down, so un-synced home writes vanish across a stop/boot cycle
(pacman installs survive because pacman syncs itself — verified
empirically on the golden). Never stop the VM between provisioning and
that sync.

`provision-golden.sh` is idempotent: FUSE runtime (AppImage execution),
`grim`/`slurp`, `python-atspi`, `webkit2gtk-4.1`, plus a manifest at
`~/.wyrd-golden/manifest.txt` and the session baseline (Wayland socket,
`org.a11y.Bus`, trial screenshot). It fails loudly on any miss — a
golden that provisions green is the whole baseline contract. It also
deletes the template's `ufw limit 22/tcp` rate-limit and allows SSH
outright: a leg opens a connection per check and trips the limit
mid-run, locking itself out with "Connection refused" (three dead legs
verified it). The Tart bridge is host-isolated; the rest of the
template firewall stays as shipped.

```sh
tart stop wyrd-linux-golden
```

Do not install Wyrd in the golden image, and do not create drives or
credentials there: legs deploy the exact artifact under test onto a
clean home, the same rule as the macOS golden.

## Legs

`leg-*.sh` drives one scenario on a disposable golden clone, mirroring
`tests/macos/`: clone, wait for the session baseline (SSH, Wayland,
a11y bus, golden manifest), deploy the exact AppImage under test, drive
the app over AT-SPI with the `guest/ax_*.py` helpers, screenshot with
`grim`, pull evidence and destroy the clone.

```sh
./tests/linux/leg-onboarding-create.sh \
  --appimage /path/to/Wyrd_0.4.0_aarch64.AppImage \
  --revision <git-sha>
```

All legs take `--keep` to leave the clone for debugging and `--revision`
to stamp `metadata.json`. `WYRD_LINUX_GOLDEN` overrides the golden name;
`WYRD_TART_PASSWORD` overrides the SSH password (default `admin`, the
template contract). `tests/linux/ssh.sh` and `scp.sh` are the only
transport: password auth via expect, guest exit status propagated, no
agent or key setup in the golden. Each guest call caps at 300 s
(`ssh.exp`); legs run longer phases as background jobs with host
polling (`WYRD_LINUX_PHASE_ROUNDS`, default 60 × 30 s).

## Flatpak install leg

`leg-install-flatpak.sh` builds, bundles, installs, and launches the
desktop Flatpak on a disposable clone — the release-time bundle
verified per PR instead of per cut. It takes a staging dir, not a
bundle: the exact layout the manifest's `type: dir` source expects
(`wyrd-desktop`, `wyrd`, the desktop file, metainfo, and icon):

```sh
# Produce the staging dir first: the wyrd CLI plus the per-arch
# desktop binary from the release tag (see
# packaging/linux/md.enesis.wyrd.yaml preparation comment).
./tests/linux/leg-install-flatpak.sh \
  --staging /path/to/staging \
  --revision <git-sha>
```

`--expect-version` overrides the expected `update build:` line
(default: the workspace `Cargo.toml` version). The golden stays
flatpak-free: the leg installs `flatpak`/`flatpak-builder` on the
clone, adds Flathub, fetches the runtime/SDK the manifest names
(version read from the manifest, never pinned in the leg), builds and
bundles, installs `--user`, proves the in-sandbox CLI reports the
exact expected version, launches the desktop, asserts it stays alive,
and screenshots it. AT-SPI driving inside the sandbox is out of scope;
process-alive plus screenshot plus in-sandbox CLI output is the v1
bar.

## Flatpak create+mount leg

`leg-flatpak-create-mount.sh` proves what the audit needs after
install: create, mount, and file-manager visibility. It takes a
prebuilt bundle plus the staging dir (the `wyrd` CLI doubles as the
out-of-sandbox mounter), then on a fresh clone: install the bundle,
generate the identity and bootstrap the drive `--no-service`
(in-sandbox CLI against an explicit `--filesystem` grant — the
sandbox home is an empty per-run view, so credential and drive paths
must live in the granted dir), mount out-of-sandbox with the staging
CLI (in-sandbox FUSE has no helper), round-trip a file, and
screenshot Folio on the live projection.

```sh
./tests/linux/leg-flatpak-create-mount.sh \
  --bundle /path/to/Wyrd.flatpak \
  --staging /path/to/staging \
  --revision <git-sha>
```

## Flatpak second-device leg

`leg-flatpak-second-device.sh` proves admission end to end on paired
fresh clones: device one (owner) acts through the installed Flatpak,
device two (newcomer) through the same-build staging CLI. Offline
ceremony, no relay: pairing-request, owner invite sealing the
invitation file (ferried host-side), newcomer join, then both sides
agree — the owner lists both members and the genesis hashes match
across the two keystores. Live sync convergence stays with the
convergence suite; the join itself states catch-up arrives on the
next mounted sync.

```sh
./tests/linux/leg-flatpak-second-device.sh \
  --bundle /path/to/Wyrd.flatpak \
  --staging /path/to/staging \
  --revision <git-sha>
```

## Rebuilding

Rebuild when the base moves (weekly upstream rebuilds) or the baseline
package set changes: delete the golden, repeat the clone above with the
new digest, update the digest in this file and in `provision-golden.sh`
callers. Legs take the golden name from `WYRD_LINUX_GOLDEN` (default
`wyrd-linux-golden`) and pin the base digest they were verified against.
