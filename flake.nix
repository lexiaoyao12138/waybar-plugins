{
  description = "Omarchy Waybar plugins (Rust + CPUI)";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        fontconfig
        freetype
      ];
      rpath = pkgs.lib.makeLibraryPath runtimeLibs;
    in
    {
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustc
          cargo
          clippy
          rustfmt
          rust-analyzer
          pkg-config
          gcc
          wayland
          wayland-protocols
          libxkbcommon
          fontconfig
          freetype
        ];

        LD_LIBRARY_PATH = rpath;
        RUSTFLAGS = "-C link-arg=-Wl,-rpath,${rpath}";
      };
    };
}
