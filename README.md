# Demonica

> 🚧 **WIP**

[Masakado · Shin Megami Tensei IV](https://github.com/K1ngst0m/Masakado) · [Dagda · Shin Megami Tensei IV: Apocalypse](https://github.com/K1ngst0m/Dagda)

<a href="https://recomplauncher.com/game/demonica"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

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

- **RecompLauncher** — Choose your copy in Easy Setup, then press Play. Game Settings and F6 use the same preferences.
- **Windows** — Extract the ZIP and run `demonica.exe`.
- **Linux** — Extract the tarball and run `./demonica`, or make the AppImage executable and open it.

Select your game when prompted. Use the arrow keys, **Enter** and **Esc**. On Steam Deck, use the left stick or D-pad to move, **A** to confirm and **B** to go back. Hold **Tab** or **LT** to see the touch screen.

Press **M** or **RT** to expand the map. Pan with movement controls or drag with the mouse. Change floors with **Q/E**, the shoulder buttons or the mouse wheel. **Backspace/Select** opens the sector list, **Y** shows the legend and **Enter/A** recenters the map.

Open settings with **F6** or **LT + Start** to adjust volume, display and battle rewards (1× to 8×). For yellow values, save your progress and choose **Restart or quit → Apply and restart**. The settings menu supports English, Japanese and Simplified Chinese. This setting only changes the menu.

For sharper English text, choose **English font → HD** in System Config or RecompLauncher. It uses your US game and Vulkan. Try 2× resolution or higher. Select **Game or pack** to restore your usual font.

Hold **Left Shift** or push the **right stick up** for 2× speed. Release to return to normal speed.

Use **Control bindings** to remap gameplay keys and buttons. Select an action and press its new key or button. If it’s in use, the two actions swap. Settings navigation stays unchanged.

**Save backups** keeps Redux and Classic separate. To bring over US Redux saves, close Citra or Azahar, then choose **Import saves**. Select a profile or its `sdmc` folder. Check the slot list before confirming. Import backs up your current saves and replaces all Redux slots, including the field save.

Drop one ZIP or texture folder onto the game window to review it. You can also browse with a controller or install through RecompLauncher.

- **Mod packages** manages file mods and translations. Try `examples/load-prompt.zip` or zip [this mod.toml](examples/load-prompt/mod.toml). Save before choosing **Apply and restart**.
- **Texture packs** manages Citra and Azahar packs across both campaigns. Toggle categories, update or remove packs here. Press **F7** to compare.

Launch with `--safe-mode` to skip installed mods and textures without removing them.

To [try Classic or switch artwork](CLASSIC.md), choose your untrimmed US `.nds` under **Original DS game** or in **RecompLauncher Setup**. If the DS file moves, select it again at startup or switch to Redux. Your Classic saves stay separate.

Standalone data lives in `%APPDATA%\demonica` on Windows or `$XDG_DATA_HOME/demonica` (usually `~/.local/share/demonica`) on Linux. RecompLauncher keeps its own profiles in `recompdata` inside the game folder.

## Build on Linux

Install Rust 1.95 or newer, SDL3 development files and a Vulkan driver. Then run these commands and select your game when prompted.

```sh
git clone --recurse-submodules https://github.com/K1ngst0m/Demonica.git
cd Demonica
cargo run --release --locked
```
