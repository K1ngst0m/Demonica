# Demonica

> 💬 **Single-screen UI feedback**
>
> Adapting the 3DS layouts and controls to a single screen takes a lot of work. With limited time, I’ve been able to polish some screens more than others. A few are still basic while I look for a better approach.
>
> If something looks off or feels awkward to use, please [open an issue](https://github.com/K1ngst0m/Demonica/issues/new?template=ui-ux.yml). Design ideas are welcome too. Your feedback helps me refine the UI.

Demonica is a single-screen PC port of *Shin Megami Tensei: Strange Journey Redux* for Windows, Linux and Steam Deck, built on [Mido](https://github.com/K1ngst0m/Mido).

https://github.com/user-attachments/assets/751eda00-fdd6-49f1-898c-2012075317c9

<a href="https://recomplauncher.com/game/demonica"><picture><source media="(prefers-color-scheme: dark)" srcset="https://recomplauncher.com/assets/press/launcher/badge-light.svg"><img alt="Get it on RecompLauncher" src="https://recomplauncher.com/assets/press/launcher/badge-dark.svg" height="48"></picture></a>

[Masakado · Shin Megami Tensei IV](https://github.com/K1ngst0m/Masakado) · [Dagda · Shin Megami Tensei IV: Apocalypse](https://github.com/K1ngst0m/Dagda)

| ![Deciding whether to shake Commander Gore’s hand, with his Nintendo DS portrait](media/screenshots/gore-handshake.webp) | ![A scan reveals a crystal in the ice caves of Antlia](media/screenshots/forma-scan.webp) | ![Approaching a gate on Antlia B1F with the minimap and party in view](media/screenshots/antlia-b1f.webp) | ![A Neutral Co-Op attack hits Morax’s weakness](media/screenshots/morax-co-op.webp) |
| :---: | :---: | :---: | :---: |
| Meeting Gore | Forma scan | Exploration | Demon Co-Op |
| ![Facing three unidentified demons in a hall of stained glass](media/screenshots/unknown-demons.webp) | ![Mastema spreads his wings beneath a violet light](media/screenshots/mastema.webp) | ![Choosing what to ask Dantalian for during negotiations](media/screenshots/dantalian.webp) | ![Comparing sword attack power with Tadano’s current equipment](media/screenshots/equipment.webp) |
| Unknown demons | Mastema | Negotiation | Equipment |
| ![Previewing Rakshasa’s stats and skills before fusion](media/screenshots/rakshasa.webp) | ![Choosing a battle command against Maya](media/screenshots/maya.webp) | ![Exploring the glowing lava caverns on Horologium B1F](media/screenshots/horologium-b1f.webp) | ![Following the map through the red tunnels of Horologium B9F](media/screenshots/horologium-b9f.webp) |
| Demon fusion | Boss battle | Horologium B1F | Horologium B9F |

## Play

Use your own decrypted US copy of *Strange Journey Redux* (`.3ds`, `.cci` or `.cia`) and a Vulkan driver. No game files are included.

- **RecompLauncher** — Choose your game in Easy Setup and press Play.
- **[Standalone](https://github.com/K1ngst0m/Demonica/releases)** — Extract the archive and run `demonica.exe` or `./demonica`. For the Linux AppImage, make it executable first.

For [Classic preview or DS artwork](CLASSIC.md), select an untrimmed US `.nds` in Setup or **Original DS game**. You can change artwork independently. Redux and Classic use separate saves.

### Controls

| Action | Keyboard | Controller |
| --- | --- | --- |
| Move · Confirm · Back | Arrows · Enter · Esc | Stick or D-pad · A · B |
| System Config | F6 | LT + Start |
| Peek at touch screen | Hold Tab | Hold LT |
| Fast-forward | Hold Left Shift | Hold right stick up |
| Toggle map | M | RT |
| Change floor | Q / E | LB / RB |
| Sectors · Legend · Recenter | Backspace · Y · Enter | Select · Y · A |

Pan with movement controls or drag. Scroll to change floors.

Hold for 2× speed by default. In **Controls & fast-forward** or RecompLauncher, pick 1.5×, 2× or 3× and choose **Hold** or **Toggle**. Audio speeds up too. Opening settings restores normal speed.

### Settings and saves

On **Volume**, press Confirm or click the label to mute or unmute without changing the volume. The same preference is available in RecompLauncher. Use `--mute` or `--unmute` for a single session.


System Config and RecompLauncher share display, volume and battle rewards (1×–8×). **Game fonts → HD** (Vulkan, 2× or higher recommended) refines the six font sheets and HUD lettering from your US game. In immersive mode, selected English text uses the bundled Noto Sans at window resolution, fitted to the original layout. Dialogue still appears one letter at a time. Custom UI textures take priority over the built-in HUD sheets. For yellow changes, save first, then choose **Restart or quit → Apply and restart**.

The first time you turn on HD, Demonica builds about 40 MiB of font and HUD textures locally. Redux and Classic share this cache under `cache/hd-text-v1` in the settings folder. Demonica checks the cache on use and rebuilds it if damaged. If it can't save the cache, it uses temporary files for that session. To rebuild it manually, close the game and delete only `cache/hd-text-v1`. Your saves and installed packs stay in their own folders.

Choose **Display style** in RecompLauncher or set `filter = "lcd"` or `filter = "crt"` in `settings.toml` before starting the game. The default is `"off"`. On Vulkan, `filter_scene` and `filter_actors` default to true and `filter_ui` to false. They apply to recognized game textures. PC menus and separately drawn touch panels stay clear. Set `filter_gain` from 10 to 13 and `sharpness` from 0 to 100. Set `anisotropy = true` to try sharper angled surfaces.

**Dungeon view** fits the 3D view to your window from 16:10 to 21:9 in immersive mode. Choose **Original 5:3** to keep the original framing. **Frame interpolation** smooths cameras, battles and menus on shared Vulkan. It starts on for new profiles. You can switch it off in Display to reduce GPU load. Sprite frames and movies keep their original timing. For recorded inputs, use `--interpolation` to enable it.

Use **Minimap** to see nearby paths, keep a wider overview or hide it. M or RT opens the full map while walking. In immersive mode, using a controller hides the map buttons. Touch the screen, move the mouse or use the keyboard to bring them back.

In System Config, remap controls or switch the settings menu to English, Japanese or Simplified Chinese.

Moving between standalone and RecompLauncher? Close the source game. In the same campaign, open **Save backups → Import saves**. Choose a detected profile or the other installation’s `user` folder. Redux also accepts Citra and Azahar `sdmc` folders.

Review the slots first. Confirming backs up your current saves and replaces **all slots in this campaign**, including the field save.

Data lives in `%APPDATA%\demonica` on Windows, `$XDG_DATA_HOME/demonica` (usually `~/.local/share/demonica`) on Linux, or the game’s `recompdata` folder under RecompLauncher.

### Mods

Drop a ZIP or texture folder onto the window, browse with a controller or install through Setup.

- **Mod packages** handles file mods and translations. Try `examples/load-prompt.zip` or zip [this mod.toml](examples/load-prompt/mod.toml).
- With translation packs enabled, choose **Mod packages → Game text** and apply to restart. **Auto** uses the first enabled language. **Original English** keeps the packs installed.
- **Texture packs** manages Citra and Azahar packs across both campaigns. Press F7 to compare.

In RecompLauncher, **Startup** applies on every Play. **Manage mods** (`--manage-mods`) opens the manager before gameplay. **Safe mode** (`--safe-mode`) skips installed mods, packs, loose overrides and HD text while keeping your campaign and saves. Choose **Play** to restore your setup.

### Recovering from a graphics crash

If the game closes unexpectedly during startup, launch it again. After an interrupted start with shared Vulkan, the next interactive launch tries a separate Vulkan device. If that start also fails, the game can try software rendering. Your saved graphics settings stay unchanged.

To request the separate device directly, set the environment variable `MIDO_RENDERER=upload`. In Steam on Linux, enter `MIDO_RENDERER=upload %command%` in Launch Options. Remove the override to restore automatic selection. As a last resort, `MIDO_RENDERER=software` runs at 1×. Slow systems may skip pictures and stretch or briefly repeat audio while rendering catches up.

### RetroAchievements

Powered by [RetroAchievements](https://retroachievements.org/). Opt in for unmodified USA Redux in Casual mode. [Redux](https://retroachievements.org/game/4929) needs a published set for online unlocks. Classic uses different rules and cannot use the DS set.

On Linux run `./ra-login.sh --game my-game.3ds` from the package directory to sign in. Use the same data directory on later launches with `--retroachievements`. Check the status in the pause menu. The SDK keeps a login token in the profile's retro folder. Keep it private. Run `./demonica --ra-logout` with the same data directory to clear it. Never include this folder in a bug report. Replays, recordings, diagnostics and headless runs disable the client.

### Reporting a problem

To [report a bug](https://github.com/K1ngst0m/Demonica/issues/new?template=bug.yml), capture one run with the same settings and mods.

- **RecompLauncher** — Select **Launch → Diagnostics → On** in game settings, then press **Play**. For a setup failure, tick **Create a setup diagnostic ZIP** during Easy Setup instead.
- **Standalone or Steam** — Add `--diagnose` to your usual launch arguments. For example, use `.\demonica.exe --diagnose` on Windows or `./demonica --diagnose` on Linux.

Reproduce the problem and quit. The diagnostics folder opens automatically on desktop. You can also select **Open Diagnostic Reports** in RecompLauncher or run `--logs` in standalone mode. After a crash, relaunch to find the interrupted run. Turn off Diagnostics or remove the flag when done. The ZIP under **diagnostics** includes local session events, selected technical settings and runtime counters. It excludes raw commands, personal paths, saves and game files. Review it before attaching it to your issue. Nothing is uploaded automatically.

Run `demonica --logs` to open the report folder, even if the game never reaches the title screen. On Windows you can also open `%APPDATA%\Mido\reports\Demonica`. On Linux use `$XDG_DATA_HOME/Mido/reports/Demonica` (normally `~/.local/share/Mido/reports/Demonica`).

The error dialog offers **Open logs** and **Copy report**. For a sudden exit, look for the session at the time of the failure. The next launch marks an unfinished session as `interrupted`. A forced exit can also leave that marker. A failure before the program starts can leave no report.

If you cannot generate a ZIP, describe the problem and include your OS, build and launch method. Reports stay local. The game keeps up to ten recent logs, each limited to 32 KiB. Please keep game files and saves private.

## Build on Linux

Install Rust 1.95+, SDL3 development files and a Vulkan driver.

```sh
git clone --recurse-submodules https://github.com/K1ngst0m/Demonica.git
cd Demonica
cargo run --release --locked
```

To sharpen HUD artwork and keep the original font, run `cargo run --release --example hd-font -- game.3ds HUD.zip --ui-only` with your US game. Drop the ZIP on the window and leave **Game fonts** at **Game or pack**.
