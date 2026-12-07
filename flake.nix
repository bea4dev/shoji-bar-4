{
  description = "shoji-bar-4, a Material 3 Expressive desktop shell for ShojiWM";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      lib = nixpkgs.lib;
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = lib.genAttrs systems;
      pkgsFor = system: import nixpkgs { inherit system; };

      # Linked at build time.
      buildInputsFor =
        pkgs: with pkgs; [
          fontconfig
          libxcb
          libxkbcommon
          linux-pam
          wayland
        ];
      # Opened with dlopen at run time (wgpu's Vulkan and EGL, libwayland, libgbm, PipeWire
      # for audio), so the binary carries them in its RUNPATH: NixOS has no /usr/lib to find
      # them in.
      runtimeLibsFor =
        pkgs: with pkgs; [
          fontconfig
          (pkgs.libgbm or mesa)
          libglvnd
          libxcb
          libxkbcommon
          linux-pam
          pipewire
          vulkan-loader
          wayland
        ];
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
        in
        rec {
          shoji-bar-4 = pkgs.rustPlatform.buildRustPackage {
            pname = "shoji-bar-4";
            version = (lib.importTOML ./Cargo.toml).package.version;

            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./src
              ];
            };

            cargoLock = {
              lockFile = ./Cargo.lock;
              # AntiWebUI comes from git; its commit is pinned in Cargo.lock.
              allowBuiltinFetchGit = true;
            };

            nativeBuildInputs = [ pkgs.pkg-config ];
            buildInputs = buildInputsFor pkgs;

            # The tests open real services (D-Bus, PipeWire) that the sandbox doesn't have.
            doCheck = false;

            # Not wrapProgram: the process keeps its name, for `pgrep shoji-bar-4` and
            # scripts/cpu-report.sh.
            postFixup = ''
              patchelf --add-rpath ${lib.makeLibraryPath (runtimeLibsFor pkgs)} $out/bin/shoji-bar-4
            '';

            meta = {
              description = "A Material 3 Expressive desktop shell for ShojiWM";
              homepage = "https://github.com/bea4dev/shoji-bar-4";
              license = with lib.licenses; [
                mit
                asl20
              ];
              mainProgram = "shoji-bar-4";
              platforms = lib.platforms.linux;
            };
          };
          default = shoji-bar-4;
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
        in
        {
          default = pkgs.mkShell {
            packages = with pkgs; [
              cargo
              clippy
              pkg-config
              rust-analyzer
              rustc
              rustfmt
            ];
            buildInputs = buildInputsFor pkgs;

            # target/release/shoji-bar-4 runs outside this shell too (ShojiWM starts it), so
            # the libraries it opens at run time go in its RUNPATH rather than LD_LIBRARY_PATH.
            RUSTFLAGS = "-C link-arg=-Wl,-rpath,${lib.makeLibraryPath (runtimeLibsFor pkgs)}";
          };
        }
      );
    };
}
