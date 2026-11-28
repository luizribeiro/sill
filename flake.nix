{
  description = "Bare-metal Rust hypervisor for Linux microVMs";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    git-hooks = {
      url = "github:cachix/git-hooks.nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      nixpkgs,
      rust-overlay,
      git-hooks,
      ...
    }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs {
        inherit system;
        overlays = [ rust-overlay.overlays.default ];
      };
      target = "x86_64-unknown-none";
      toolchain = pkgs.rust-bin.stable."1.98.1".minimal.override {
        targets = [ target ];
        extensions = [ "rustfmt" ];
      };
      guest = pkgs.callPackage ./guest/guest.nix { };
      guestPaths = {
        SILL_GUEST_KERNEL = "${guest}/bzImage";
        SILL_GUEST_INITRD = "${guest}/initramfs.cpio.gz";
      };
      bootImage = pkgs.callPackage ./nix/boot-image.nix {
        inherit guestPaths target toolchain;
      };
      qemuCheck =
        name: image: extraArgs:
        pkgs.runCommand name { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests/qemu-smoke.py} ${image} ${pkgs.qemu}/bin/qemu-system-x86_64 ${pkgs.lib.escapeShellArgs extraArgs}
          touch "$out"
        '';
      hooks = import ./nix/git-hooks.nix {
        inherit toolchain;
        inherit (git-hooks.lib.${system}) run;
      };
    in
    {
      packages.${system} = {
        default = bootImage;
        boot-image = bootImage;
        guest = guest;
      };

      devShells.${system}.default = pkgs.mkShell (
        guestPaths
        // {
          packages = hooks.enabledPackages ++ [
            toolchain
            pkgs.binutils
            pkgs.gdb
            pkgs.git
            pkgs.python3
            pkgs.qemu
          ];
          inherit (hooks) shellHook;
        }
      );

      checks.${system} = {
        pre-commit = hooks;
        serial-markers = pkgs.runCommand "sill-serial-markers" { nativeBuildInputs = [ pkgs.python3 ]; } ''
          python3 ${./tests}/qemu-smoke-test.py
          touch "$out"
        '';
        boot-contract = pkgs.runCommandCC "sill-boot-contract" { nativeBuildInputs = [ toolchain ]; } ''
          rustc --edition=2024 --test ${./monitor}/tests/boot_contract.rs -o boot-contract
          ./boot-contract
          touch "$out"
        '';
        boot = qemuCheck "sill-qemu-smoke" "${bootImage}/sill-monitor.bin" [ ];
        guest-boot = qemuCheck "sill-guest-smoke" guestPaths.SILL_GUEST_KERNEL [
          "--"
          "-initrd"
          guestPaths.SILL_GUEST_INITRD
          "-append"
          "console=ttyS0 quiet rdinit=/init"
        ];
      };
    };
}
