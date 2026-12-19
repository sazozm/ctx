{
  description = "ctx — find and pack the right files into an AI/clipboard context";

  inputs.nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" ];
      forEachSystem = f: nixpkgs.lib.genAttrs systems (system: f (import nixpkgs { inherit system; }));

      packagesBySystem =
        pkgs:
        let
          ctx = pkgs.callPackage ./package.nix { };
        in
        {
          inherit ctx;
          default = ctx;
        };
    in
    {
      packages = forEachSystem packagesBySystem;

      overlays.default = final: prev: {
        ctx = prev.callPackage ./package.nix { };
      };

      devShells = forEachSystem (
        pkgs:
        let
          rust = pkgs.rustPackages_1_100;
        in
        {
          default = pkgs.mkShell {
            name = "ctx-dev";
            nativeBuildInputs = with pkgs; [
              pkg-config
              rust.cargo
              rust.rustc
              rust.clippy
              rust.rustfmt
              rust-analyzer
            ];
          };
        }
      );

      formatter = forEachSystem (pkgs: pkgs.nixfmt);
    };
}
