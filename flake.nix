{
  description = "Development shell for Secret Project 331";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    flake-utils.url = "github:numtide/flake-utils";

    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      nixpkgs,
      flake-utils,
      rust-overlay,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        # The nixpkgs Node crashes under pnpm on macOS; use the official upstream
        # binaries there instead (keeps node and pnpm's embedded nodejs-slim stable).
        # Bump version+hash together:
        # nix-prefetch-url https://nodejs.org/dist/v<VER>/node-v<VER>-darwin-arm64.tar.xz
        nodeVersion = "26.13.0";
        officialNodeSrcs = {
          aarch64-darwin = {
            url = "https://nodejs.org/dist/v${nodeVersion}/node-v${nodeVersion}-darwin-arm64.tar.xz";
            sha256 = "0vjv96i5ccnnhdy3gp0d8lkassbxph2pj5l1x03w17yzv63k2nvg";
          };
          x86_64-darwin = {
            url = "https://nodejs.org/dist/v${nodeVersion}/node-v${nodeVersion}-darwin-x64.tar.xz";
            sha256 = "1612570xvvnd47j18kgrmaqnw1z2xh7380hcjfmy34hsk2y3dmlb";
          };
        };
        officialNodeOverlay = final: prev:
          prev.lib.optionalAttrs (prev.stdenv.isDarwin && officialNodeSrcs ? ${system}) (
            let
              officialNode = prev.stdenvNoCC.mkDerivation {
                pname = "nodejs-official";
                version = nodeVersion;
                src = prev.fetchurl officialNodeSrcs.${system};
                dontStrip = true;
                dontFixup = true;
                installPhase = ''
                  runHook preInstall
                  mkdir -p "$out"
                  cp -R ./* "$out/"
                  runHook postInstall
                '';
                passthru = {
                  inherit (prev.nodejs) pkgs;
                  python = prev.python3;
                };
                meta = {
                  mainProgram = "node";
                  platforms = prev.lib.platforms.darwin;
                };
              };
            in
            {
              nodejs = officialNode;
              nodejs_26 = officialNode;
              nodejs-slim = officialNode;
              nodejs-slim_26 = officialNode;
            }
          );

        pkgs = import nixpkgs {
          inherit system;
          overlays = [
            rust-overlay.overlays.default
            officialNodeOverlay
          ];
        };

        lib = pkgs.lib;

        # Must match packageManager in package.json: older pnpm can't parse
        # lockfile.includeResolutionSettings in pnpm-workspace.yaml, and nixpkgs lags behind.
        # Bump version+hashes together:
        # nix-prefetch-url https://registry.npmjs.org/@pnpm/exe.<PLATFORM>/-/exe.<PLATFORM>-<VER>.tgz
        pnpmVersion = "12.17.0";
        pnpmPlatforms = {
          x86_64-linux = { name = "linux-x64"; sha256 = "1m69jc8dmc8i2aj6vj27bnnx2gskjhd6vpw8fj7msxl21z87273c"; };
          aarch64-linux = { name = "linux-arm64"; sha256 = "0l2x24j4163s3c8pyf6xq28sf105216dkxc29pimbaf3m9j04zh1"; };
          x86_64-darwin = { name = "darwin-x64"; sha256 = "00gzhlh62ik76cs7pzlq58vf3iwk3snw7s5ln18synxcjbkil7d5"; };
          aarch64-darwin = { name = "darwin-arm64"; sha256 = "0wm5n2pfqwlw5l6czm58j5y210bjfszdcy5ckzyajjgrjxvir4kz"; };
        };
        pnpm = pkgs.stdenv.mkDerivation {
          pname = "pnpm";
          version = pnpmVersion;
          src = pkgs.fetchurl (
            let platform = pnpmPlatforms.${system}; in
            {
              url = "https://registry.npmjs.org/@pnpm/exe.${platform.name}/-/exe.${platform.name}-${pnpmVersion}.tgz";
              inherit (platform) sha256;
            }
          );
          nativeBuildInputs = [ pkgs.makeWrapper ] ++ lib.optional pkgs.stdenv.isLinux pkgs.autoPatchelfHook;
          buildInputs = lib.optional pkgs.stdenv.isLinux pkgs.stdenv.cc.cc.lib;
          installPhase = ''
            runHook preInstall
            install -Dm755 pnpm "$out/bin/pnpm"
            ln -s "$out/bin/pnpm" "$out/bin/pn"
            makeWrapper "$out/bin/pnpm" "$out/bin/pnpx" --add-flag dlx
            runHook postInstall
          '';
          meta.mainProgram = "pnpm";
        };
        rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;

        opensslPkgConfigPath = lib.makeSearchPath "lib/pkgconfig" [
          pkgs.openssl.dev
          pkgs.zlib.dev
        ];

        mkPackageManagerStub =
          name: hint:
          pkgs.writeShellScriptBin name ''
            echo "error: ${name} is not used in this project." >&2
            echo "Use pnpm instead. ${hint}" >&2
            exit 1
          '';

        packageManagerStubs = [
          (mkPackageManagerStub "npm" "Example: pnpm install, pnpm run <script>.")
          (mkPackageManagerStub "npx" "Example: pnpm exec <pkg>, or pnpm dlx <pkg>.")
          (mkPackageManagerStub "yarn" "Example: pnpm install, pnpm run <script>.")
          (mkPackageManagerStub "yarnpkg" "Example: pnpm install, pnpm run <script>.")
        ];

        # eslint and prettier were replaced by oxlint and oxfmt. Stub the removed binaries so an
        # accidental `eslint`/`prettier` (or `pnpm exec eslint`, which falls through to PATH) prints
        # how to run the real tools instead of "command not found" now that the packages are gone.
        mkRemovedToolStub =
          name: replacement: hint:
          pkgs.writeShellScriptBin name ''
            echo "error: ${name} was removed from this project; use ${replacement} instead." >&2
            echo "${hint}" >&2
            exit 1
          '';

        removedToolStubs = [
          (mkRemovedToolStub "eslint" "oxlint" "Run: pnpm run lint (autofix) or pnpm run lint:ci (check only).")
          (mkRemovedToolStub "prettier" "oxfmt" "Run: pnpm run format (write) or pnpm run format:check (check only).")
        ];

        # passwd-only getent when /usr/bin/getent is missing (Tilt). Exit 0 only if every key matched.
        getentCompat = pkgs.writeShellScriptBin "getent" ''
          if [ -x /usr/bin/getent ]; then
            exec /usr/bin/getent "$@"
          fi

          if [ "''${1:-}" = "passwd" ]; then
            shift

            if [ "$#" -eq 0 ]; then
              cat /etc/passwd
              exit 0
            fi

            any_missing=0
            for key in "$@"; do
              found=0
              printed_uids=""
              while IFS=: read -r name pass uid gid gecos home shell; do
                if [ "$name" = "$key" ] || [ "$uid" = "$key" ]; then
                  case " $printed_uids " in
                    *" $uid "*) ;;
                    *)
                      printf '%s:%s:%s:%s:%s:%s:%s\n' "$name" "$pass" "$uid" "$gid" "$gecos" "$home" "$shell"
                      printed_uids="$printed_uids $uid"
                      ;;
                  esac
                  found=1
                fi
              done < /etc/passwd

              if [ "$found" -eq 0 ]; then
                any_missing=1
              fi
            done

            if [ "$any_missing" -eq 1 ]; then
              exit 2
            fi
            exit 0
          fi

          echo "getent compatibility wrapper only supports passwd without host getent" >&2
          exit 2
        '';

        # The `playwright-cli` command from the @playwright/cli npm package
        # (https://playwright.dev/agent-cli/introduction). Not the @playwright/test runner
        # used by system-tests, and not in nixpkgs, so we assemble it from its three npm
        # tarballs and drive it with the nixpkgs Chromium baked into the wrapper, avoiding
        # any browser download. Bump all three hashes together when raising the version.
        playwrightCliVersion = "0.1.14";
        playwrightAlpha = "1.61.0-alpha-1781023400000";
        playwrightCli = pkgs.stdenvNoCC.mkDerivation {
          pname = "playwright-cli";
          version = playwrightCliVersion;
          dontUnpack = true;

          nativeBuildInputs = [ pkgs.makeWrapper ];

          srcCli = pkgs.fetchurl {
            url = "https://registry.npmjs.org/@playwright/cli/-/cli-${playwrightCliVersion}.tgz";
            hash = "sha512-DoKzrzEN/ivdxFy61Kbqzsz/U4+6F6Nk1Psu9hSYYYriqhzifW57VuNciuXjFS5Xuyhb8aXcy5hCgbDdqr3EIg==";
          };
          srcPlaywright = pkgs.fetchurl {
            url = "https://registry.npmjs.org/playwright/-/playwright-${playwrightAlpha}.tgz";
            hash = "sha512-8TRUG3IvwaAhuVm6k3C5vB7CwC5Fxq76DCCxOgPr6r1dpTedDwxlmdOBUkSZ0zxfxP14jcuPxi86/Trq4eA03w==";
          };
          srcPlaywrightCore = pkgs.fetchurl {
            url = "https://registry.npmjs.org/playwright-core/-/playwright-core-${playwrightAlpha}.tgz";
            hash = "sha512-UdtUd9qnCO0zvb8p3OvOZpelY6mA40mTb3NmWGuMtrD+hqqWuorWCPlSGwj7jw/LEB9AxvYLHTL1CJi2flvksg==";
          };

          installPhase = ''
            runHook preInstall

            modules="$out/lib/node_modules"
            mkdir -p "$modules/@playwright/cli" "$modules/playwright" "$modules/playwright-core"
            tar -xzf "$srcCli"           --strip-components=1 -C "$modules/@playwright/cli"
            tar -xzf "$srcPlaywright"    --strip-components=1 -C "$modules/playwright"
            tar -xzf "$srcPlaywrightCore" --strip-components=1 -C "$modules/playwright-core"

            makeWrapper ${pkgs.nodejs_26}/bin/node "$out/bin/playwright-cli" \
              --add-flags "$modules/@playwright/cli/playwright-cli.js" \
              --set-default PLAYWRIGHT_MCP_EXECUTABLE_PATH ${pkgs.chromium}/bin/chromium

            runHook postInstall
          '';

          meta = {
            description = "Playwright CLI (@playwright/cli) for coding agents, driving the nixpkgs Chromium";
            mainProgram = "playwright-cli";
            platforms = pkgs.lib.platforms.linux;
          };
        };

        projectCliPackages = [
          pkgs.actionlint
          pkgs.kubectl
          pkgs.kubectx
          pkgs.kustomize
          pkgs.oxipng
          pkgs.skaffold
          pkgs.sqlx-cli
          pkgs.stern
          pkgs.zizmor
        ];
        localClusterPackages = [
          pkgs.ctlptl
          pkgs.kind
          pkgs.minikube
          pkgs.tilt
        ];
        linuxOnlyPackages = lib.optionals pkgs.stdenv.isLinux [
          getentCompat
          playwrightCli
          pkgs.mold
        ];
        pathPriorityPackages = packageManagerStubs ++ removedToolStubs ++ [
          pkgs.nodejs_26
          rustToolchain
        ]
        ++ projectCliPackages
        ++ localClusterPackages
        ++ linuxOnlyPackages;
        shellSupportPackages = [
          pkgs.bc
          pkgs.cargo-chef
          pkgs.cargo-deny
          pkgs.cargo-edit
          pkgs.cargo-watch
          pkgs.cmake
          pkgs.coreutils
          pkgs.curl
          pkgs.file
          pkgs.findutils
          pkgs.fish
          pkgs.gcc
          pkgs.git
          pkgs.git-lfs
          pkgs.gnumake
          pkgs.gnugrep
          pkgs.gnused
          pkgs.gnutar
          pkgs.gzip
          pkgs.jq
          pkgs.libclang
          pkgs.moreutils
          pkgs.openssl
          pkgs.pkg-config
          pnpm
          pkgs.postgresql
          pkgs.python3
          pkgs.redis
          pkgs.rsync
          pkgs.systemfd
          pkgs.which
          pkgs.zlib
          pkgs.zstd
          pkgs.svgo
        ];

        pathPriorityBinPath = lib.makeBinPath pathPriorityPackages;

        nodeShellPathPriorityPackages = packageManagerStubs ++ removedToolStubs ++ [ pkgs.nodejs_26 ];
        clusterShellPathPriorityPackages =
          nodeShellPathPriorityPackages ++ projectCliPackages ++ [ pkgs.minikube ];
        rustShellPathPriorityPackages =
          nodeShellPathPriorityPackages
          ++ [
            rustToolchain
            pkgs.sqlx-cli
          ]
          ++ lib.optional pkgs.stdenv.isLinux pkgs.mold;

        # If you add or rename an attr or shellHook export in rustBuildEnv or the shells
        # below, also update the matching env-var list in
        # .github/actions/setup-nix-env/action.yml — it forwards a fixed set of names into
        # CI steps, not the whole environment.
        rustBuildEnv = {
          # tikv-jemalloc-sys configure uses -O0 -Werror; glibc fortify warns
          # without optimization, so disable only fortify/fortify3 from Nix defaults.
          hardeningDisable = [
            "fortify"
            "fortify3"
          ];
          OPENSSL_INCLUDE_DIR = "${pkgs.openssl.dev}/include";
          OPENSSL_LIB_DIR = "${pkgs.openssl.out}/lib";
          LIBCLANG_PATH = lib.makeLibraryPath [ pkgs.libclang.lib ];
          # Cargo resolves subcommands from $CARGO_HOME/bin before $PATH, so rustup's
          # cargo-clippy shim shadows this toolchain's one. Pointing rustup at the Nix
          # toolchain stops that shim from swapping in a rustc that cannot load the proc
          # macros built here.
          RUSTUP_TOOLCHAIN = "${rustToolchain}";
        };
        rustBuildShellHook = ''
          export PKG_CONFIG_PATH="${opensslPkgConfigPath}''${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"

          if [ -z "''${RUSTFLAGS:-}" ] && command -v mold >/dev/null 2>&1; then
            export RUSTFLAGS="-C link-arg=-fuse-ld=mold"
          fi
        '';
      in
      {
        devShells.default = pkgs.mkShell (
          rustBuildEnv
          // {
            packages = pathPriorityPackages ++ shellSupportPackages;
            TILT_DISABLE_ANALYTICS = "1";

            shellHook = ''
              export PATH="${pathPriorityBinPath}:$PATH"
              ${rustBuildShellHook}

              # Base images are amd64-only, so on arm64 hosts (Apple Silicon) build for
              # linux/amd64 under emulation — else skaffold fails with "no match for platform".
              # Only sets it when the user hasn't.
              if [ -z "''${SKAFFOLD_PLATFORM:-}" ]; then
                case "$(uname -m)" in
                  arm64 | aarch64) export SKAFFOLD_PLATFORM="linux/amd64" ;;
                esac
              fi
            '';
          }
        );

        # For the headless-lms CI jobs: builds and tests the Rust workspace natively and runs
        # pnpm for the OpenAPI formatting, without the default shell's cluster tools and Chromium.
        devShells.rust = pkgs.mkShell (
          rustBuildEnv
          // {
            packages = rustShellPathPriorityPackages ++ [
              pkgs.cmake
              pkgs.gcc
              pkgs.gnumake
              pkgs.libclang
              pkgs.openssl
              pkgs.pkg-config
              pnpm
              pkgs.zlib
              pkgs.zstd
            ];
            shellHook = ''
              export PATH="${lib.makeBinPath rustShellPathPriorityPackages}:$PATH"
              ${rustBuildShellHook}
            '';
          }
        );

        # For CI jobs that only need Node: the default shell's closure (Chromium, Rust, clang, …)
        # takes minutes to fetch on a runner with an empty Nix store.
        devShells.node = pkgs.mkShell {
          packages = nodeShellPathPriorityPackages ++ [
            pnpm
            pkgs.rsync
          ];
          shellHook = ''
            export PATH="${lib.makeBinPath nodeShellPathPriorityPackages}:$PATH"
          '';
        };

        # For CI jobs that build images and drive a cluster: the build runs inside Docker, so
        # they skip the default shell's Rust, clang and Chromium.
        devShells.cluster = pkgs.mkShell {
          packages =
            clusterShellPathPriorityPackages
            ++ [
              pkgs.bc
              pkgs.git-lfs
              pkgs.jq
              pkgs.moreutils
              pnpm
              pkgs.rsync
            ];
          shellHook = ''
            export PATH="${lib.makeBinPath clusterShellPathPriorityPackages}:$PATH"
          '';
        };
      }
    );
}
