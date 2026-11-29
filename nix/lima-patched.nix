# Patched Lima for the macOS 27 human-path rehearsal VM.
#
# The stock Lima cannot pass macOS 27 first-login screens. The fork adds
# Apple's VZMacGuestProvisioningOptions first-boot path (P1), auto-login
# (A1) and pre-boot TCC entries (B2). This is a dev-only package: the
# release closure never resolves it.
{ fetchFromGitHub, lima, perl }:

lima.overrideAttrs (old: {
  pname = "lima-patched";
  version = "2.3.0-dev-p1";

  src = fetchFromGitHub {
    owner = "trodemaster";
    repo = "lima";
    rev = "1a0cbeff6e9d63483cfe661d266b4775f86a4b3b";
    hash = "sha256-mQAavAkfjylqayU8JTS2+Qq3o5Qer7HipWFYIgfYlT8=";
  };

  vendorHash = "sha256-RNAPjuspt8PYRtPanoqWjoNHlgfJ+ypziX44EdvAyOI=";
  nativeBuildInputs = (old.nativeBuildInputs or [ ]) ++ [ perl ];

  # Upstream fork has no preset for cliclick. Add one so the guest installer
  # can send real mouse and keyboard events from a LaunchAgent. In place of
  # a checked-in .patch (whose context lines trip git diff --check), patch
  # the Go source directly during the Nix patch phase.
  postPatch = (old.postPatch or "") + ''
    perl -0pi -e 's/(\t"lima-guestagent-full-disk-access": \{.*?\n\t\},\n)/$1\t"cliclick-accessibility": {\n\t\t{\n\t\t\tservice: "kTCCServiceAccessibility",\n\t\t\tclient:  "\/opt\/local\/bin\/cliclick",\n\t\t},\n\t},\n/s' pkg/guestpatch/macos/tcc_darwin.go
  '';
})
