{
  description = "Turn an AI agent into a secretary of your own";

  # CI pushes main's builds here. Nix asks before trusting a flake's
  # substituter, so this offers the cache rather than imposing it.
  nixConfig = {
    extra-substituters = [ "https://akasha.cachix.org" ];
    extra-trusted-public-keys = [
      "akasha.cachix.org-1:IKORLaQ63lPW8cm8b8OR1DcbnZqH4OwXSzaAZLXQp3c="
    ];
  };

  inputs = {
    nixpkgs.url = "https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz";
    rust-overlay = {
      url = "git+https://github.com/oxalica/rust-overlay?shallow=1";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    crane.url = "github:ipetkov/crane";
    nix-github-release = {
      url = "github:lambdalisue/nix-github-release/v0.1.3";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
      crane,
      nix-github-release,
      ...
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f system);
      pkgsFor =
        system:
        import nixpkgs {
          inherit system;
          overlays = [ (import rust-overlay) ];
        };
    in
    {
      packages = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
          inherit (pkgs) lib;
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          craneLib = (crane.mkLib pkgs).overrideToolchain (_: rust);
          # The tag this flake was fetched at, from VERSION; see
          # github:lambdalisue/nix-github-release.
          version = nix-github-release.lib.version { inherit self; };
          # What the pages drawn in the browser are made with, laid out as
          # web/bun.lock names it. `bun install` is not used: what it leaves
          # differs between systems, so no single hash would hold, and a hash
          # of the whole would have to be renewed with every dependency.
          webModules = import ./nix/bun-modules.nix {
            inherit pkgs;
            lock = ./web/bun.lock;
          };
          web = pkgs.stdenvNoCC.mkDerivation {
            name = "akasha-web";
            src = lib.fileset.toSource {
              root = ./web;
              fileset = lib.fileset.difference ./web (
                lib.fileset.unions [
                  (lib.fileset.maybeMissing ./web/node_modules)
                  (lib.fileset.maybeMissing ./web/dist)
                  (lib.fileset.maybeMissing ./web/dist-new)
                ]
              );
            };
            nativeBuildInputs = [ pkgs.bun ];
            dontConfigure = true;
            buildPhase = ''
              export HOME=$TMPDIR
              ln -s ${webModules}/node_modules node_modules
              bun --bun node_modules/vite/bin/vite.js build
            '';
            installPhase = "cp -R dist $out";
          };
          build = {
            pname = "akasha";
            # Cargo.toml's placeholder, so the dependency layer stays cached
            # across releases; the package itself is stamped with the version.
            version = "0.0.0";
            src = lib.fileset.toSource {
              root = ./.;
              fileset = lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./build.rs
                ./crates
                ./src
                ./tests
                ./skills
              ];
            };
            cargoExtraArgs = "--locked --bin akasha";
            strictDeps = true;
            buildInputs = lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.libiconv ];
            # The bubblewrap that confines the agent, so that the installed
            # program does not depend on what is on PATH.
            AKASHA_BWRAP = lib.optionalString pkgs.stdenv.hostPlatform.isLinux "${pkgs.bubblewrap}/bin/bwrap";
            # The tests run in CI and with `just test`.
            doCheck = false;
          };
          akasha = craneLib.buildPackage (
            nix-github-release.lib.stampCargo { inherit pkgs version; } (
              build
              // {
                cargoArtifacts = craneLib.buildDepsOnly build;
                preBuild = ''
                  mkdir -p web
                  cp -R ${web} web/dist
                '';
                doInstallCheck = true;
                installCheckPhase = ''
                  bash ${./scripts/check-keychain.sh} "$out/bin/akasha"
                  bash ${./scripts/check-pages.sh} "$out/bin/akasha"
                '';
                meta.mainProgram = "akasha";
              }
            )
          );
        in
        {
          inherit akasha;
          default = akasha;
        }
      );

      devShells = forAllSystems (
        system:
        let
          pkgs = pkgsFor system;
          rust = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
        in
        {
          # Builds for macOS on Linux: `just darwin` and the release. Apple's
          # SDK is an input of the build alone; nothing of it is shipped.
          cross = pkgs.mkShell {
            packages = [
              (rust.override { targets = [ "aarch64-apple-darwin" ]; })
              pkgs.bun # Makes the pages drawn in the browser
              pkgs.cargo-zigbuild
              pkgs.just
              pkgs.llvm # llvm-otool, to see what a binary links
              pkgs.perl # Release stamping
            ];
            # What rustc targets by default; C sources follow it too.
            MACOSX_DEPLOYMENT_TARGET = "11.0";
            SDKROOT = pkgs.runCommand "macos-sdk-26.1" { } ''
              mkdir -p "$out"
              tar -xJf ${
                pkgs.fetchurl {
                  url = "https://github.com/joseluisq/macosx-sdks/releases/download/26.1/MacOSX26.1.sdk.tar.xz";
                  sha256 = "beee7212d265a6d2867d0236cc069314b38d5fb3486a6515734e76fa210c784c";
                }
              } -C "$out" --strip-components=1
            '';
          };
          default = pkgs.mkShell {
            # Say why each package beyond these is here.
            packages = [
              rust
              pkgs.just
              pkgs.bun # Makes the pages drawn in the browser
            ]
            ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isDarwin [ pkgs.libiconv ]
            # Confines the agent on Linux; `just confinement` needs it.
            ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.bubblewrap ];
          };
        }
      );

      formatter = forAllSystems (system: nixpkgs.legacyPackages.${system}.nixfmt);
    };
}
