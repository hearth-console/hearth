# Test ROMs

Programs written for this repository and built from source by `cargo xtask`;
no ROM file is checked in. The PlayStation games shared by several
tests are written in Rust, in
[`bathynomos-test-ps1`](../bathynomos-test-ps1/src/lib.rs), those of the
Master System and the Game Gear in
[`bathynomos-test-sega-8-bit`](../bathynomos-test-sega-8-bit/src/lib.rs),
those of the GameCube and the Wii in
[`bathynomos-test-gamecube-wii`](../bathynomos-test-gamecube-wii/src/lib.rs),
those of the Dreamcast in
[`bathynomos-test-dreamcast`](../bathynomos-test-dreamcast/src/lib.rs),
that of the PlayStation 2, with the system software that starts it, in
[`bathynomos-test-playstation2`](../bathynomos-test-playstation2/src/lib.rs),
and the PSP game in
[`bathynomos-test-psp`](../bathynomos-test-psp/src/lib.rs).

- `bathynomos-test/`: a Game Boy Advance program for the game scenarios. A band at
  the top of the screen changes colour every frame, a row of squares lights up
  for held buttons, a square wave plays (an octave higher while A is held),
  and battery RAM holds the signature `HRTH`, then the boot count, the number
  of 60-frame periods played and the number of button presses, as
  little-endian 32-bit numbers.
- `two-screens/`: a DS program for the scenario with two outputs. It shows the
  band on the upper screen and the squares on the lower one, plays the same
  sound, and keeps the same numbers in the cartridge's save chip.

Build them, the games in Rust that the scenarios play, and the cover and
the packages, one of them damaged, that the import scenario puts beside
`bathynomos-test.gba`, with `cargo xtask test-rom`; it needs `arm-none-eabi-gcc`.
