# Demonica

> 🚧 **WIP**

[Masakado · Shin Megami Tensei IV](https://github.com/K1ngst0m/Masakado) · [Dagda · Shin Megami Tensei IV: Apocalypse](https://github.com/K1ngst0m/Dagda)

Demonica is a single-screen PC port of *Shin Megami Tensei: Strange Journey Redux* built on [Mido](https://github.com/K1ngst0m/Mido).

Explore the Schwarzwelt with your map and party in view. Scan for hidden enemies, plan a full turn of attacks, and choose which skills your demons inherit.

| ![Descending through the ice caves of Antlia](media/screenshots/antlia.webp) | ![Facing Morax with a full party](media/screenshots/morax.webp) | ![Scanning for a hidden enemy in Bootes](media/screenshots/enemy-search.webp) |
| :---: | :---: | :---: |
| Exploration | Battle | Enemy Search |
| ![Talking to Zelenin in the command room](media/screenshots/command-room.webp) | ![Deciding whether to change Pixie’s Agi into Marin Karin](media/screenshots/skill-mutation.webp) | ![Previewing Makara’s skills before fusion](media/screenshots/fusion.webp) |
| Dialogue | Skill mutation | Demon fusion |

## Play

Bring your own decrypted US copy of *Strange Journey Redux* (`.3ds`, `.cci` or `.cia`). No game files are included.

[Download Demonica for Windows or Linux](https://github.com/K1ngst0m/Demonica/releases). You’ll need a Vulkan driver.

- **Windows** — Extract the ZIP and run `demonica.exe`.
- **Linux** — Extract the tarball and run `./demonica`, or make the AppImage executable and open it.

Select your game when prompted. Use the arrow keys to move, **Enter** to confirm and **Esc** to go back. Press **M** or **RT** to expand the map. Hold **Tab** or **LT** to see the touch screen.

**Battle rewards** default to 1×. In RecompLauncher, choose separate EXP and Macca multipliers up to 8× under **Battle rewards**. For standalone play, try `demonica --game "game.3ds" --exp 4 --macca 8`. Switching back to 1× keeps rewards already earned.

In **RecompLauncher**, add your untrimmed US `.nds` in Setup to [try Classic or use DS artwork](CLASSIC.md). Choose each separately under **Game**. Switching campaigns keeps separate saves.

## Build on Linux

Install Rust 1.95 or newer, SDL3 development files and a Vulkan driver. Then run these commands and select your game when prompted.

```sh
git clone --recurse-submodules https://github.com/K1ngst0m/Demonica.git
cd Demonica
cargo run --release --locked
```
