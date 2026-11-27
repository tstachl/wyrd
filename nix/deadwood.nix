# Pinned Deadwood release binary.
#
# Neither pinned nixpkgs provides deadwood-rs, and the upstream repository
# has no flake. Use the published release tarballs with their SHA-256
# checksums, so the dev shell and CI run the same analyzer without a
# source build or a floating `cargo install`.
{ pkgs }:

let
  version = "1.0.1";
  releases = {
    "aarch64-darwin" = {
      triple = "aarch64-apple-darwin";
      sha256 = "b28a326685ecd38746fbbdf7a6a21fe603a7b6cc72003bc672227ec340899058";
    };
    "x86_64-darwin" = {
      triple = "x86_64-apple-darwin";
      sha256 = "66debc166d6aeb3486668f82baa037d8530858c1520bd8a6541bd0193bdbedf1";
    };
    "x86_64-linux" = {
      triple = "x86_64-unknown-linux-gnu";
      sha256 = "d7a7244bff23c0d0834fdacf9ebaa146523e4799a0ca951afd0377083cd05bab";
    };
    "aarch64-linux" = {
      triple = "aarch64-unknown-linux-gnu";
      sha256 = "3d7f887a2484d7c6b32d16f94914d1125f133103245550b9459d0587af33d838";
    };
  };
  system = pkgs.stdenv.system;
  release = releases.${system} or (throw "deadwood: no pinned release for ${system}");
in
pkgs.stdenv.mkDerivation {
  pname = "deadwood";
  inherit version;

  src = pkgs.fetchurl {
    url =
      "https://github.com/rlorenzo/deadwood-rs/releases/download/v${version}/deadwood-v${version}-${release.triple}.tar.gz";
    sha256 = release.sha256;
  };

  # The Linux release is linked against /lib64/ld-linux, which does not
  # exist in a Nix closure. Patch it to the store interpreter and give
  # it the compiler runtime libraries. Darwin binaries need no patch.
  nativeBuildInputs = pkgs.lib.optionals pkgs.stdenv.isLinux [ pkgs.autoPatchelfHook ];
  buildInputs = pkgs.lib.optionals pkgs.stdenv.isLinux [ pkgs.stdenv.cc.cc.lib ];

  installPhase = ''
    runHook preInstall
    mkdir -p "$out/bin"
    install -m 755 deadwood "$out/bin/deadwood"
    runHook postInstall
  '';

  meta = with pkgs.lib; {
    description = "Rust workspace dead-code and dependency analyzer";
    homepage = "https://github.com/rlorenzo/deadwood-rs";
    license = licenses.mit;
    platforms = builtins.attrNames releases;
  };
}
