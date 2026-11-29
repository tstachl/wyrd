{ pkgs, inputs, config, ... }:
let
  inherit (pkgs.lib) optionals optionalString makeSearchPath;
  inherit (pkgs.stdenv.hostPlatform) isLinux isDarwin isAarch64;
  unstable = import inputs.nixpkgs-unstable { system = pkgs.stdenv.system; };
in
{
  env.NGIT_RELAY_TIMEOUT_SECS = 5;
  env.NGIT_RELAY_CONNECT_TIMEOUT_SECS = 5;

  # macOS developer-signing inputs from SecretSpec (keyring). Values are
  # resolved from the developer's keyring, never committed. `or ""` keeps
  # evaluation usable when an optional value is absent: no identity means
  # the dev installer stays ad-hoc, not a broken shell. The installer maps
  # these names onto its own signing posture (see install-dev.sh).
  env.APPLE_IDENTITY = config.secretspec.secrets.APPLE_IDENTITY or "";
  env.APPLE_TEAM_ID = config.secretspec.secrets.APPLE_TEAM_ID or "";
  env.APPLE_SIGN_APEX = config.secretspec.secrets.APPLE_SIGN_APEX or "";
  env.APPLE_PROVISIONING_PROFILE = config.secretspec.secrets.APPLE_PROVISIONING_PROFILE or "";
  env.APPLE_APP_PROVISIONING_PROFILE = config.secretspec.secrets.APPLE_APP_PROVISIONING_PROFILE or "";

  # Tauri on Linux discovers GIO modules (libgiognutls.so for HTTPS)
  # and GSettings schemas only through these vars; nothing sets them
  # implicitly. The plural GSETTINGS_SCHEMAS_PATH is a devenv-local
  # intermediate, not a GLib standard — the actual GLib mechanism is
  # XDG_DATA_DIRS, and the variable is only ever consumed by the
  # enterShell prepend below. An implementation that copies this
  # stanza must preserve the data flow (schema dirs into
  # XDG_DATA_DIRS), not the name.
  env.GIO_MODULE_DIR = optionalString isLinux
    "${unstable.glib-networking}/lib/gio/modules";
  env.GSETTINGS_SCHEMAS_PATH = optionalString isLinux
    (makeSearchPath "share/gsettings-schemas" [
      unstable.gsettings-desktop-schemas
      unstable.gtk3
    ]);

  languages.javascript.enable = true;
  languages.javascript.bun.enable = true;
  # Single-bun-version scheme: the shell resolves bun from
  # nixpkgs-unstable — the same rev the flake's `desktop.frontend`
  # and `page.check` commands use — instead of floating on
  # devenv-nixpkgs rolling. Both sides stay on one bun, so a local
  # `bun install` can never rewrite the lockfile into a format CI
  # cannot parse.
  languages.javascript.bun.package = unstable.bun;
  # Same rev for nodejs: the package bins CI execs (vite,
  # svelte-check run under a node shebang) run under the shell's
  # node too. nodejs-slim preserves the current slim build; the
  # pinned rev carries the same 24.22.3 both sides already run.
  languages.javascript.package = unstable.nodejs-slim;
  languages.rust.enable = true;
  languages.rust.toolchainFile = ./rust-toolchain.toml;

  # Toolchain-selection profiles (needs devenv >= 1.9; local: 2.4.0).
  # At most two profiles, explicit activation only
  # (`devenv --profile <name> shell`): no hostname/user
  # auto-activation — the same command must not behave differently
  # depending on where an agent runs it. direnv stays on the default
  # shell; no secrets in committed configuration. A future
  # `macos-signing` profile would `extends = [ "native-apple" ]`
  # with narrowly scoped release tooling only.
  profiles.native-apple.module = {
    # Null the Nix Apple SDK: the default shell injects
    # DEVELOPER_DIR/SDKROOT, hijacking the /usr/bin shims away from
    # the system Apple toolchain that Swift builds, Xcode runs, and
    # Stage 4 signing need. Nulling restores conventional Apple
    # discovery (xcode-select, xcrun). Rust under this profile is
    # informational, not a guarantee: the contract is that the
    # default shell stays hermetic; the native profile is explicitly
    # allowed different SDK semantics.
    apple.sdk = null;

    # Nulling the SDK does not stop the Darwin cc-wrapper setup hook,
    # which unconditionally exports DEVELOPER_DIR/SDKROOT at shell
    # entry (nixpkgs darwin-sdk-setup.bash). enterShell runs after
    # the hooks, so unset here — genuinely unset, not empty, which
    # is what `test -z "${VAR+x}"` asserts downstream. This is
    # shell-local to the profile; the default shell is untouched.
    #
    # Same story for PATH: Nix's xcbuild xcrun shadows /usr/bin/xcrun
    # and knows no macOS SDK ("unable to find sdk: 'macosx'"), so
    # drop its entry — narrowly, by name, leaving every other entry
    # alone. Scripts additionally address /usr/bin/xcode-select and
    # /usr/bin/xcrun by absolute path, so they survive the shadow in
    # both shells.
    enterShell = ''
      unset DEVELOPER_DIR SDKROOT
      PATH=$(printf '%s' "$PATH" | tr ':' '\n' | grep -v xcbuild | paste -sd: -)
      export PATH
    '';
  };

  packages = with unstable; [
    bats
    cargo-audit
    cargo-deny
    cargo-nextest
    cargo-tauri
    pkg-config
    shellcheck
    # Dead-code and dependency analyzer. Neither pinned nixpkgs provides
    # it, so nix/deadwood.nix pins the release binary and checksum.
    (pkgs.callPackage ./nix/deadwood.nix { })
    # Agent-facing development CLI (verbs encode the correct procedure);
    # see gate.toml and docs/collaboration-workflow.md.
    inputs.gate.packages.${pkgs.stdenv.system}.default
  ] ++ optionals isLinux [
    # Fast parallel linker for large debug artifacts. Only wired up when we
    # add .cargo/config.toml with -fuse-ld=mold; falls back to the system
    # linker without it.
    mold
    # Native deps required by Tauri's *-sys crates on Linux
    # (GLib/GTK/WebKit). No Android SDK, no GStreamer/media stack —
    # Wyrd v0.4 has no camera or media path. macOS needs nothing
    # Nix-side: system WKWebView via Xcode, same split as FUSE
    # (stubs for build, system facility at runtime).
    glib
    # Provides GIO's libgiognutls.so TLS backend; without it WebKitGTK
    # fails every HTTPS request with "TLS support is not available".
    # GIO_MODULE_DIR above points GLib at its modules.
    glib-networking
    # Installs org.gtk.* schemas (FileChooser etc.).
    gsettings-desktop-schemas
    gtk3
    webkitgtk_4_1
    libsoup_3
    gdk-pixbuf
    cairo
    pango
    harfbuzz
    atk
    dbus
    librsvg
  ] ++ optionals isDarwin [
    # Build-time headers/stubs for fuser's libfuse probes (fuse.pc from
    # nixpkgs, fuse3.pc from our own stubs: nix/macfuse3-stubs.nix).
    macfuse-stubs
    (pkgs.callPackage ./nix/macfuse3-stubs.nix { })
    # Stock limactl for the Linux wyrd-alpha legs. The macOS acceptance
    # harness no longer needs the patched fork (Tart owns that lifecycle).
    unstable.lima
  ] ++ optionals (isDarwin && isAarch64) [
    # Tart owns the macOS acceptance VM lifecycle. 2.42.0 exposes
    # --provisioning-opts (Apple's VZMacGuestProvisioningOptions), which
    # replaces the patched Lima first-boot path. Apple Silicon only.
    unstable.tart
  ];

  # FUSE on darwin is a build/runtime split: the stubs above only cover
  # compiling and linking (headers + fuse.pc/fuse3.pc; devenv wires
  # PKG_CONFIG_PATH to their pkgconfig dirs automatically, so the manual
  # `export PKG_CONFIG_PATH=...` from fuser's README for `nix-env`
  # installs is not needed here). Mounting at runtime still needs the
  # real system macFUSE (kernel extension,
  # /Library/Filesystems/macfuse.fs), which nix cannot provide.
  # Revisit if/when we target FUSE 3 on Linux.

  # GLib resolves GSettings schemas (org.gtk.Settings.FileChooser etc.)
  # at runtime via XDG_DATA_DIRS/<dir>/glib-2.0/schemas — the
  # GSETTINGS_SCHEMAS_PATH above is only consumed by wrapper hooks
  # that unwrapped binaries never see. Prepend the versioned schema
  # dirs so WebKitGTK apps don't abort with "Settings schema ... is
  # not installed".
  enterShell = optionalString isLinux ''
    export XDG_DATA_DIRS="$GSETTINGS_SCHEMAS_PATH:$XDG_DATA_DIRS"
  '';

  git-hooks.hooks = {
    # Mirrors the CI clippy lanes (`rust.yaml` gates-fast: `rust-clippy`
    # plus the mount-free `rust-clippy-nomount` lane): workspace-wide,
    # all targets (unit tests included — bare `cargo clippy` never
    # compiles them), with warnings denied, in both feature
    # configurations. A mount-gated test import once shipped green
    # locally and failed CI exactly here, because the default hook
    # checked neither test targets nor the `--no-default-features`
    # build.
    clippy = {
      enable = true;
      # `language: system` hooks exec the entry directly with no
      # shell, so the two invocations need an explicit `bash -c`
      # wrapper — a bare `&&` would be passed to cargo as literal
      # argv (which is exactly how this read the first time it ran).
      entry = "bash -c \"cargo clippy --workspace --all-targets -- -D warnings && cargo clippy --workspace --all-targets --no-default-features -- -D warnings\"";
      files = "\\.rs$";
      pass_filenames = false;
    };
    # Mirrors the CI rustdoc lane (`rust.yaml` gates-fast: `rust-doc`):
    # broken and private-item intra-doc links plus redundant targets
    # denied workspace-wide. RUSTDOCFLAGS (not RUSTFLAGS) carries the
    # rustdoc lints.
    rustdoc = {
      enable = true;
      name = "rustdoc";
      entry = "bash -c 'RUSTDOCFLAGS=\"-D rustdoc::broken_intra_doc_links -D rustdoc::private_intra_doc_links -D rustdoc::redundant_explicit_links\" cargo doc --no-deps --workspace --color never'";
      files = "\\.rs$";
      pass_filenames = false;
    };
    rustfmt.enable = true;
    nixpkgs-fmt.enable = true;
    commitizen.enable = true;

    # Dead-code gate: findings are baselined, so only new deny-level
    # findings fail. The tool reads sources without compiling and takes
    # about two seconds on this workspace.
    deadwood = {
      enable = true;
      name = "deadwood";
      entry = "deadwood check .";
      files = "^(crates/.*|Cargo\\.toml|Cargo\\.lock|deadwood\\.toml|deadwood-baseline\\.json|nix/deadwood\\.nix)$";
      pass_filenames = false;
    };

    # Dependency-policy gates run on push, not on commit: `cargo audit`
    # fetches the advisory database over the network, and both checks scan
    # the whole lockfile. Policy itself lives in deny.toml; CI enforces the
    # same checks so a push without hooks installed is still caught.
    cargo-audit = {
      enable = true;
      entry = "cargo audit";
      stages = [ "push" ];
      pass_filenames = false;
    };
    cargo-deny = {
      enable = true;
      entry = "cargo deny check";
      stages = [ "push" ];
      pass_filenames = false;
    };

    # Marketing honesty gate: claims on apps/marketing/index.html stay pinned to
    # their backing docs/ sections (apps/marketing/map.json + apps/marketing/map.lock.json),
    # plus the shared-brand pin (apps/shared/check.ts: marketing's vendored
    # font copies, the Held geometry, and the token hex in both consumers).
    # Runs only when the page, the mapping, the brand, or the docs change.
    page-check = {
      enable = true;
      name = "page docs mapping";
      entry = "bun run apps/marketing/check.ts && bun run apps/shared/check.ts";
      files = "^(apps/marketing/|apps/shared/|apps/desktop/src/app\\.css|docs/|README\\.md)";
      pass_filenames = false;
    };

    # Documentation link gate: every local Markdown link must resolve
    # (files exist, #anchors match a heading). Archived reviews are
    # frozen evidence and exempt by design. Runs when prose or the
    # checker itself changes; docs-only PRs run no Rust CI, so this is
    # their mechanical check alongside review.
    doc-links = {
      enable = true;
      name = "doc links";
      entry = "bash .ngit/scripts/tests/test-doc-links.sh";
      files = "^(docs/|README\\.md|AGENTS\\.md|CONTRIBUTING\\.md|ROADMAP\\.md|CHANGELOG\\.md|\\.ngit/scripts/tests/test-doc-links\\.sh)$";
      pass_filenames = false;
    };

    # Shell helper tests: the stub suites run when the helpers, their
    # library, or the suites themselves change, so broken ngit ceremony
    # semantics never ship green.
    shell-tests = {
      enable = true;
      name = "shell tests";
      entry = "bash .ngit/scripts/tests/run-all.sh";
      files = "^\\.ngit/scripts/(ngit\\.sh|tests/.*\\.sh)$";
      pass_filenames = false;
    };

    # Shell syntax gate: a stray `done` once shipped and invalidated a
    # 40-minute suite run after all its evidence was collected (bash
    # parses incrementally, so nothing failed until the final step).
    # bash -n parses only its first file argument, so the entry is a
    # wrapper that sweeps every staged shell script (passing them
    # straight to `bash -n` would check exactly one and report green).
    # Pinned by tests/harness/test-bash-syntax.sh.
    bash-syntax = {
      enable = true;
      name = "bash syntax (bash -n)";
      entry = "bash tests/harness/check-bash-syntax.sh";
      files = "\\.sh$";
      pass_filenames = true;
    };
  };

  # Release tooling: `build` wraps `.ngit/scripts/build.sh`,
  # which builds every distribution tarball this machine can produce
  # (native, Rosetta, and remote-builder legs with host capability
  # detection). Input is pinned to the release tag in a detached
  # worktree, never the working copy.
  scripts.build.exec = "${./.ngit/scripts/build.sh} \"$@\"";

  # Workspace dead-code check. Run from the repo root whatever the
  # caller's directory, so the config and baseline are always found.
  # Extra arguments reach `deadwood check` (for example
  # `--write-baseline` after an intentional cleanup).
  scripts.deadwood-check.exec = ''
    cd "$DEVENV_ROOT" && exec deadwood check "$@"
  '';

  # Desktop development: `wyrd-desktop` runs the Tauri app in dev
  # mode. The Tauri project lives in `crates/wyrd-desktop`
  # (non-default split layout), so the script enters that directory
  # first — the hook paths in `tauri.conf.json` assume it. Extra
  # arguments forward to `cargo tauri dev` (e.g. `-- --drive-dir …`
  # once the binary runs).
  scripts.wyrd-desktop.exec = ''
    cd "$DEVENV_ROOT/crates/wyrd-desktop" && exec cargo tauri dev "$@"
  '';
}
