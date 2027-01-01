{
  description = "Ambiente de desenvolvimento Rust para o calcli";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      sistemas = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
        "x86_64-darwin"
      ];
      paraCadaSistema = f:
        nixpkgs.lib.genAttrs sistemas (system:
          f (import nixpkgs { inherit system; }));
    in {
      devShells = paraCadaSistema (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            rust-analyzer
            cargo-deny
            hyperfine
            gnumake
          ];

          RUST_SRC_PATH = "${pkgs.rust.packages.stable.rustPlatform.rustLibSrc}";
        };
      });
    };
}
