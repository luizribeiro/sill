{ run, toolchain }:

run {
  src = ../.;
  hooks = {
    check-toml.enable = true;
    end-of-file-fixer.enable = true;
    nixfmt.enable = true;
    shellcheck.enable = true;
    trim-trailing-whitespace.enable = true;
    rustfmt = {
      enable = true;
      packageOverrides = {
        cargo = toolchain;
        rustfmt = toolchain;
      };
      settings = {
        manifest-path = "monitor/Cargo.toml";
        check = true;
      };
    };
  };
}
