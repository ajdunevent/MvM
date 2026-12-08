<p align="center">
  <img src="data/icons/hicolor/scalable/apps/net.dunevent.MachinesVsMachines.svg" width="128" alt="Machines vs Machines icon">
</p>

# Machines vs Machines

A tower defense game for GNOME and Phosh, built with Rust and libadwaita

Waves of robots march along a winding path toward your heart. Build towers beside the path, upgrade them, and sell them when the plan changes, so that nothing gets through. This is a port of [Machines vs. Machines](https://launchpad.net/machines-vs-machines), the Ubuntu Touch game by Michael Zanetti with artwork by Michał Prędotka, keeping its rules, levels, artwork, music, and sounds.

## Screenshots

<p align="center">
  <img src="docs/screenshots/phone-landscape.png" width="800" alt="An ice level on a phone held sideways, with the tower panel at the side">
</p>

<p align="center">
  <img src="docs/screenshots/phone-portrait.png" height="600" alt="A level on a phone held upright, with the board split into two halves">
  <img src="docs/screenshots/levels.png" height="600" alt="Level selection with stars earned">
</p>

<p align="center">
  <img src="docs/screenshots/tower-info.png" width="800" alt="Details of the Cannon and its four upgrade levels">
</p>

<p align="center">
  <img src="docs/screenshots/desktop.png" width="800" alt="A space level in a desktop window">
</p>

## Features

### The original game

- 30 levels, from sandy islands to ice, space, and the sea floor
- Nine towers with four upgrade levels each, from cannons to plasma spheres
- Easy, medium, and hard difficulty, each with its own progress
- Stars earned on every level unlock new towers
- The original music and sound effects, and the illustrated how-to-play guide

### Phone and desktop

- Built for phone screens first, in portrait or landscape
- The layout adapts to the window: a side panel on short screens, a bottom tower bar on tall ones, and on very narrow screens the board splits into two halves so the squares stay big enough to tap
- Controls can move to the left side for left-handed play

## Installing

### Flatpak (recommended)

| <a href="https://ajdunevent.github.io/AJHub/"><picture><source media="(prefers-color-scheme: dark)" srcset="https://ajdunevent.github.io/AJHub/badges/button-dark.svg"><img src="https://ajdunevent.github.io/AJHub/badges/button-light.svg" alt="AJHub, published with FrogPak" height="48"></picture></a> | <a href="https://furihub.github.io/repo/"><picture><source media="(prefers-color-scheme: dark)" srcset="https://furihub.github.io/repo/badges/button-dark.svg"><img src="https://furihub.github.io/repo/badges/button-light.svg" alt="FuriHub, published with FrogPak" height="48"></picture></a> |
| --- | --- |
| x86_64 & aarch64 | aarch64 only |

### Building from source

Flatpak builds use `build-aux/dev.sh`, which asks for the architecture, the output, and the build profile.

To run straight from the source tree, you need GTK 4.14, libadwaita 1.5, and the ALSA development files:

```sh
cargo run --release
cargo test
```

`cargo test` checks that the level pack loads, that an undefended level is lost and a defended one is won, and that every sound decodes.

## AI Disclaimer

This project has relied extensively on AI-assisted development, primarily Anthropic's Claude (various models), under human direction and manual testing.

### Contribution Profile

```
Phase                    Human █                  ░ AI
───────────────────────────────────────────────────────
Requirements & Scope      100% ████████████████████  0%
Architecture & Design      60% ████████████░░░░░░░░ 40%
Implementation             10% ██░░░░░░░░░░░░░░░░░░ 90%
Testing                    80% ████████████████░░░░ 20%
Documentation              20% ████░░░░░░░░░░░░░░░░ 80%
```

## License

GPL-3.0-only, like the original game. See [LICENSE](LICENSE).

The game design, levels, and artwork are from the original Machines vs. Machines by Michael Zanetti and Michał Prędotka. The music is by Kevin MacLeod (incompetech.com), licensed under CC BY 3.0; the in-game credits list every sound.
