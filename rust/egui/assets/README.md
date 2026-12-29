# egui assets

- `ferris-icon.ico`: multi-size Windows executable and window icon (16, 24, 32, 48, 64 as 32-bit BGRA DIB;
  128, 256 as PNG), embedded via `build.rs` for File Explorer, taskbar, and title bar.
  Regenerate from the PNG with:
  `py scripts/make-ico.py rust/egui/assets/ferris-icon.ico rust/egui/assets/ferris-icon.png`.
- `ferris-icon.png`: the window's icon (title bar and taskbar): Ferris the crab, from
  [rust-lang/rust-artwork](https://github.com/rust-lang/rust-artwork) (`mascot/ferris-flat-noshadow.png`),
  drawn by Karen Rustad Tölva, who waived all copyright and related rights (CC0, see https://rustacean.net/).
  Trimmed, scaled and centred on a transparent 128x128 square.
