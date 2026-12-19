{ lib, pkgs }:

pkgs.rustPlatform.buildRustPackage {
  pname = "ctx";
  version = "0.1.0";

  src = lib.cleanSourceWith {
    src = ./.;
    filter =
      path: _type:
      let
        name = builtins.baseNameOf path;
      in
      name != "target" && name != ".git" && name != "result";
  };

  cargoLock.lockFile = ./Cargo.lock;

  doCheck = true;

  meta = {
    description = "Find and pack the right files into an AI/clipboard context";
    license = lib.licenses.mit;
    mainProgram = "ctx";
    platforms = lib.platforms.linux;
  };
}
