# NorthstarClient

A Minecraft Java launcher and client manager for Windows 10 and 11 (64-bit). Every profile is a separate installation with its own version, mods, packs, settings and worlds.

NorthstarClient is an independent project with its own code and artwork. **It is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.**

## Start it

1. Unpack `dist/NorthstarClient-0.5.6-windows-x64.zip` anywhere and run `NorthstarClient.exe`. No installer or administrator rights are needed.
2. The program is not code-signed, so Windows SmartScreen may warn about an unknown publisher.
3. Create a profile. You can set up profiles, mods, packs and settings and download the game files straight away.
4. **Playing needs a Microsoft sign-in, which you have to set up once** (next section).

### Set up Microsoft sign-in

NorthstarClient has its own app registration at Microsoft, so there is nothing to set up: open Settings > Accounts and choose **Sign in with Microsoft**. Mojang approved the registration on 18 December 2026. If you build your own version, register your own app for personal Microsoft accounts, turn on **Allow public client flows**, ask for approval at <https://aka.ms/mce-reviewappid> and enter the client ID in Settings > Accounts. It is an identifier, not a secret.

You then sign in on Microsoft's website with a short code. NorthstarClient never asks for your password. It launches only accounts for which Minecraft's service confirms ownership of the Java Edition.

## What it does

| Area | Features |
|---|---|
| Library and profiles | Create, rename, edit, duplicate, back up and restore (always as a new profile), export and import (`.mrpack`, with settings and lists), delete to the recycle bin. Releases first, snapshots optional and labelled. Fabric and Quilt. |
| Jump back in | The worlds and servers of a profile with their pictures, the last one played first. One click starts Minecraft and goes straight there (Minecraft 1.20 and newer). |
| Launching | Official Mojang files with checksums, the right Java for each version (found, chosen, or downloaded from Mojang into NorthstarClient's own folder), memory limit, checked JVM arguments, repair. |
| Discover | Two separate sources: **Modrinth** and **OneClient Curated** (a public community list; mods are installed from Modrinth). Mods, resource packs, shaders and Modrinth modpacks, with licence, size, dependencies, change notes and a link to the official page. Several can be selected and installed together. Every change is listed before it happens. |
| Mods, packs, shaders | Switches, compatibility and conflict notes, updates, removal to the recycle bin, pack order, local `.jar` and `.zip` files after a safety check. |
| In the game | A night sky behind Minecraft's menus, with a button that swaps to the normal look. "See the stars" shows your worlds up to 64 chunks away. Practice times measures your own fighting moves. A star badge marks NorthstarClient players in the player list and above their heads. (All with Fabric on Minecraft 26.4, 26.3 and 1.21.11.) |
| While you play | An optional in-game mod screen (Fabric on the same three versions). Changes made while the game runs wait for a restart, and one button restarts the game and goes back to the same world or server. |
| Performance | A Speed page that names missing speed mods (Sodium, Lithium, FerriteCore, ImmediatelyFast, Entity Culling, Dynamic FPS) and settings that cost a lot, each with one button. Renderer choice per profile, including VulkanMod with checks and one-click undo, Minecraft's own OpenGL or Vulkan choice (26.2 and newer), graphics presets, memory, optional benchmark. |
| Settings | Launcher defaults, plus Minecraft's own audio, mouse and key settings, accounts, privacy, cache and backups. Mod config editor for JSON, TOML and properties files. |
| Problems | Safe Mode, restore points with one-click return, and a review of suspected mods. Logs with personal details hidden. After a crash: an explanation, the renderer in use, next steps, and a report you can read before saving it. |
| Protection | Known cheat clients are not installed and not started. Other programs are kept out of the running game. |

Keyboard: `Ctrl+1` to `Ctrl+5` switch pages, `Ctrl+N` new profile, `Ctrl+F` search, `F5` refresh, `Alt+Left` back, `Esc` closes a dialog. NorthstarClient follows the Windows settings for contrast and animations, names its controls for screen readers, and can scale its text up to 160%.

### Several mods at once

Tick the box in the corner of mods in Discover or in a profile's list. In Discover, the selection stays while you search, change pages or switch the source. "Download selected" adds the mods they need, leaves out what does not fit and says why. If one download fails, nothing is installed. "Delete selected" names the files first and moves them to the recycle bin.

CurseForge is no longer supported. Mods that came from there stay in their profiles as local files.

### When a profile stops working

Each profile has a **Rescue** tab. The same choices appear on the crash page.

- **Restore points.** Before mods or packs are installed, updated or removed, NorthstarClient keeps the profile as it is: mods, packs, mod configs, pack order, Minecraft version and loader. If the next start fails, the crash page shows what going back would change and does it with one click. The state you leave becomes a restore point too. Worlds are not part of it; use "Back up" for those. The newest 10 points are kept. They take little space, because unchanged files are linked, not copied. Config folders over 300 MB are left out.
- **Safe Mode** starts the profile once as plain Minecraft, without its loader and mods. No mod file is touched. Game options you change there are put back afterwards. Don't open worlds with modded blocks in it: Minecraft removes those blocks. NorthstarClient offers a backup first.
- **Review mods** lists your mods with the likeliest causes first: named in the last error, changed since the last start that worked, or made for another version. Tick some, and NorthstarClient switches them off and starts again. The original list stays until you choose "Keep this list" or "Put the original list back".

### Move a profile to another computer

**Export** writes a `.mrpack` file that other launchers can read too. It holds the Minecraft version, the loader, the memory, window and Java settings, and the lists of mods, resource packs and shaders. Files from Modrinth are stored as links. Worlds and game options are left out unless you tick them. Accounts, sign-in tokens, the server list, screenshots and logs are never included.

**Import from another launcher** copies whole instances: mods, configs, game options, key binds, server list, packs, worlds, screenshots, memory and Java settings. The Modrinth App, Prism Launcher, PolyMC, MultiMC, ATLauncher, OneClient, Lunar Client and the Minecraft Launcher are found by themselves; any other instance can be picked by its folder. The other launcher's files are only read, and its accounts, logs and caches stay behind. Known cheat clients are left out, and mods that look like one arrive switched off. Forge and NeoForge instances are listed but can't be imported. Lunar Client's own HUD mods and cosmetics are part of that client, so only your own mods, settings, packs and worlds come over from it. Only checksums of the files go to Modrinth, so that they can be updated later.

**Import of a `.mrpack` file** asks Modrinth about every file before anything is created, and lists what will be added, what is no longer available, what is made for another version, and what is blocked. Items that don't fit are left out unless you decide otherwise. An import always creates a new profile.

### Cheat clients and injectors

- NorthstarClient recognises Prestige Client, Meteor, Wurst, LiquidBounce, BleachHack and some others by the code in their files, also under another name or inside another mod. It does not install them and does not start a profile that contains one. It offers to switch the file off, and deletes nothing.
- A file with at least four typical cheat functions is stopped as well, but you can look at it and allow that exact file.
- **Keep other programs out of the game** (Settings > Game, on at first) closes the Minecraft process to other programs, which is how injectors such as Prestige Client's put their code into it. Overlays and recorders that work from inside the game, such as OBS game capture, may stop working. Use window capture instead, or switch it off.

This has limits. New or disguised clients can be missed, a program that runs as administrator can get around it, and it is not an anti-cheat for servers. Everything happens on your computer, and nothing is reported to anyone.

### Menu background

Profiles with **Fabric on Minecraft 26.4, 26.3 or 1.21.11** start with NorthstarClient's own night sky behind the menus instead of Minecraft's moving panorama. It is a 4K picture that sways slowly from side to side while its stars flare. Buttons and sliders in the menus get a nebula look with small stars, and light up in gold under the mouse. Minecraft's logo, texts and the places of the buttons stay as they are.

- The small **star button** at the top right of the title screen swaps to Minecraft's own background and buttons and back. The choice is saved for that profile. If the launcher is closed, it lasts until you close the game.
- To start the game without it, switch off **NorthstarClient menu background** in the profile's settings. If the in-game mod screen and "See the stars" are off too, the game starts without any NorthstarClient mod.
- If you set the panorama speed to 0 in Minecraft's accessibility options, the picture and its stars stand still.
- Worlds, servers and everything you see while playing stay unchanged. Safe Mode and other versions show Minecraft's normal menus.

### See the stars

Minecraft shows a world up to 32 chunks away. With **See the stars** it is up to **64**, in your own worlds, with **Fabric on Minecraft 26.4, 26.3 or 1.21.11**. It is off at first. Switch it on in the profile's settings, or in Minecraft's Video Settings, also while you play. With Sodium, it is on Sodium's video page under NorthstarClient.

- **Memory.** Every chunk in sight stays in memory. 64 chunks need a memory limit of 8 GB, and the launcher raises the limit when you switch this on. With 6 GB it is 48 chunks, below that 32.
- **Speed.** The game has about four times as much to draw as at 32 chunks, so it gets slower. Sodium helps a lot and works with this.
- **New land** has to be made before it can be shown. The first time, that takes a few minutes.
- **Servers** decide themselves how far they send, often around 10 chunks and never more than 32. No client can show what a server never sent, and NorthstarClient asks for no more than Minecraft itself can.
- **Keep visited land in view** is a second switch, also off at first. It works on servers, together with See the stars: land you have been to stays in view until you leave the server or go to another dimension, as far as your memory limit allows. It looks as you last saw it, without players or animals, and is updated when you come back. It is not saved to disk, and the server is asked for nothing. Some servers may not allow this, so read their rules first. With the mod Bobby installed, which does the same, it stays out of the way.
- Minecraft's own render distance setting is not changed. It applies again as soon as you switch this off, and in Safe Mode.

### Practice times

A stopwatch for your own moves, on from the start with **Fabric on Minecraft 26.4, 26.3 and 1.21.11**, in your own worlds and on servers. The switch is in the profile's settings.

| Style | Moves |
|---|---|
| Sword and axe | Crit, hit timing, combo, W-tap, shield break |
| Mace | Stun slam, wind charge smash, elytra smash, swap to mace |
| Crystal | Crystal, obsidian crystal, anchor, new totem after a pop |
| Cart | Insta cart, crossbow cart |
| UHC | Rod to hit, bucket pick-up, water clutch, bow draw |
| Pot and SMP | Healing potion, pearl to hit |

The last times show up at the side for a few seconds, and you can move or hide them. **Practice** in the pause menu, or the Y key (you can change it in Minecraft's controls), shows your best, average, median and spread, a graph of your last 50 tries, how often each time came up, and a table of every try. It says for each move what is timed. The times are taken from your key presses, on your side of the connection.

It never plays for you, gives no sign of when to hit, sends nothing, and shows nothing about other players. The times stay in the profile's folder, in `northstar/practice.json`. Some servers have rules about mods, so read them first.
### Mods while you play

Switch on **In-game mod screen** in a profile's settings. It works with **Fabric on Minecraft 26.4, 26.3 and 1.21.11 only** so far, and is off at first. NorthstarClient then starts the game with a small mod of its own, which adds a "Mods" button to the pause menu and the title screen. The mod is not copied into your mods folder.

- Search Modrinth for mods, resource packs and shaders, and press **Install**. What a mod needs is installed too, and the screen says so. **Installed** lists what the profile has, with a Remove button. Every change has an Undo button until the restart. If a choice would replace something, or another mod still needs what you remove, you are asked first. The OneClient Curated list is in the launcher itself.
- **Mods are never loaded or unloaded while Minecraft runs.** New files are downloaded and checked now and wait in the profile's `pending` folder. Removed files stay until the game has closed. NorthstarClient then makes all changes together, keeps the old files in the profile's `backups` folder, and puts everything back if one step fails.
- **Restart now** does that for you: Minecraft closes and saves, the changes are put in place, and the game starts again and goes straight back to the world or server you were on. It takes as long as a normal start. The launcher has to stay open for this. Its own window has the same button, for every version, but only the in-game mod can tell it where you are. Without that mod, the game opens on the title screen. After a Realm it does too.
- Resource packs can be used at once. Minecraft reloads them itself. They get a "Use now" button.
- If the launcher is closed, the screen says so and still lists the mods that are running.
- The same queue works from the launcher window for every version: what you add or remove while the game runs waits until it closes.

The screen talks to the launcher through a Windows named pipe, not a network port. Only your Windows user can open it, Windows refuses connections from other computers, and the launcher answers only the game process it started, which also has to know a random key. The mod sends nothing to game servers and takes nothing from them. It tells the launcher which world or server you are on, so that a restart can lead back there. The launcher passes it on to nobody. It keeps the last 30 servers and when you joined them in the profile's folder (`joined.json`), for the list "Jump back in". Like any program you run, another mod in the same game could misuse this channel, so add only mods you trust.

### Launcher access

Optional, and not active in this build. A project that runs its own server can let people ask for access by email, see [docs/ACCESS.md](docs/ACCESS.md). It never replaces the Microsoft sign-in.
### OneClient Curated

This tab reads the public bundle list in [Polyfrost's GitHub repository](https://github.com/Polyfrost/DataStorageV2). NorthstarClient is not affiliated with or endorsed by Polyfrost or OneClient, and contains none of their files or artwork. PolyPlus, which adds OneClient's own friends menu, cosmetics and badge, is left out. Mods that bring OneConfig, OneClient's settings menu, are marked, and "Select all visible" skips them. Entries without a Modrinth project only link to their official source.

### VulkanMod

Optional, per profile and experimental. It may make the game faster or slower. NorthstarClient offers it only if a release exists for exactly your Minecraft version and loader, checks the graphics card, lists known conflicts, and calls everything else "not verified". It can work on a copy of the profile, and it always keeps the earlier mod list for one-click undo.

### Benchmark

Experimental: it has not completed a run with a real game yet. It plays a temporary copy of a world with fixed settings and reads the frames per second that Minecraft 26.1 and newer report. That is one value per second. Frame-time percentiles need a recording from Intel's PresentMon, which you can add to a result.

## Limitations

**Not implemented yet**

- Forge and NeoForge. Their installers run their own programs during setup, which needs separate, careful work.
- The menu background, "See the stars" and the in-game mod screen for other versions than 26.4, 26.3 and 1.21.11, and for Quilt.
- An in-game HUD or FPS overlay. Apart from the optional mod screen, NorthstarClient draws nothing inside the game. It shows the memory and processor use of the running game in its own window; F3 shows frames per second.

**Good to know**

- If you say yes to the question on the Library page, NorthstarClient tells you about a new version. It installs it only when you press **Update now**, and only if the project signed it. Then it starts again. If its folder can't be changed, it says so and leaves the old version as it is.
- The Microsoft sign-in, a game start and playing on a server worked with one real account on one computer. See [docs/TEST_REPORT.md](docs/TEST_REPORT.md).
- The benchmark has not been proven with a real game. It may fail to close the game by itself and then give no result. See the test report.
- The access service was tested with a local preview mailbox. Sending through a real mail provider was not.
- Every launch needs a valid sign-in. There is no offline mode.
- Key binds can be changed only for Minecraft 1.13 and newer.
- Mod settings show a description, range or choices only if the config file contains them. Other formats open in a text editor.
- Presets change settings. They do not promise a certain frame rate.
- The check for cheat clients knows certain clients and typical function names. Finding nothing does not mean that a mod is harmless.
- The safety check for local files finds dangerous archives, not harmful code. Minecraft mods can run any code, so add only mods you trust.

## Privacy

There are no analytics, crash uploads, presence messages or telemetry. Settings > Privacy lists every service and has one button that turns off all optional ones.

| Service | Used for | Optional |
|---|---|---|
| Mojang | Version list, game files, Java | Needed to install |
| Fabric and Quilt | Loader versions and files | Only for profiles that use them |
| Microsoft, Xbox Live, Minecraft services | Sign-in and ownership check | Needed to play |
| Modrinth | Search, downloads, updates. It receives your search words, the game version and loader, and checksums of mods that came from Modrinth | Yes, on |
| Modrinth images | Project icons | Yes, on |
| OneClient curated list | Public files from GitHub, when you open that tab. Sends nothing about you | Yes, on |
| Automatic mod update check | Checks when you open a mod list | Yes, off |
| Launcher update check | Reads a signed file from the project's website at start-up, and downloads a new version from GitHub and installs it if you press the button. Sends nothing about you | Yes, off until you say yes |
| Discord status | Shows "Playing NorthstarClient" in your Discord profile while a game runs, through the Discord app on your computer. It gets the Minecraft version, the loader and the start time, not your profile's name, world, server or account | Yes, on |
| Player badge | While you are on a server: your player ID and a proof from Minecraft that it is yours, to a list on Google's Firebase, and the player IDs of people whose names you see. Not which server, and no account token. Anyone who knows your player ID could find out that you are playing | Yes, on |
| Launcher access requests | Your email address and code, only when you press a button there | Yes, not active in this build |

Each service may contact only a fixed list of HTTPS hosts, which is checked again after every redirect. Account tokens go only to Microsoft, Xbox Live and Minecraft services, and to Minecraft itself when you launch it.

## Where things are stored

Everything is in `%LOCALAPPDATA%\Northstar`. Set the environment variable `NORTHSTAR_DATA_DIR` to use another folder.

| Path | Content |
|---|---|
| `settings.json`, `accounts.json` | Settings; account names and IDs, no tokens. The account file is encrypted by Windows for your user |
| `allowed-mods.json` | Checksums of suspicious files that you allowed |
| `profiles\<id>\` | `profile.json`, `content.json` (where each mod and pack came from), `game\` (unless you chose another folder), `backups\` (replaced files and restore points), `pending\` (changes that wait for a restart), `rescue.json` (the state after the last start), `line.json` (address and key of the private channel, encrypted, only while the game runs) |
| `shared\` | Game files used by all profiles, and the in-game mod |
| `runtimes\` | Java downloaded by NorthstarClient |
| `backups\` | Backups made with "Back up" |
| `logs\`, `cache\`, `staging\` | Launcher log; version list, curated list and images (can be cleared in Settings > Storage); unfinished downloads, cleared at start-up |
| `removed\` | Profiles that could not be moved to the recycle bin |

The long-lived sign-in is stored in Windows Credential Manager under `NorthstarLauncher/…`. Short-lived tokens stay in memory. Remove your accounts in the app before deleting the folder, so that these entries are deleted too.

## Build it

You need Rust 1.100 or newer for `x86_64-pc-windows-gnu` and a MinGW-w64 GCC with `windres` on the PATH. If you keep both in a `.toolchain` folder here, `env.ps1` finds them:

```powershell
. .\env.ps1              # this PowerShell window only
cargo test --workspace
cargo build --release    # target\release\NorthstarClient.exe
.\tools\package.ps1      # dist\NorthstarClient-<version>-windows-x64.zip
```

- `core/`: all launcher logic, without any interface code.
- `app/`: the interface, built with [egui](https://github.com/emilk/egui). No embedded browser.
- `companion/`: the in-game mod with the menu background, the far view and the mod screen, in Java. `tools\companion.ps1` compiles it into `core/assets/`, once for each supported Minecraft version. The sources are written for 26.3, and `companion/versions/` lists the names that differ in others. `tools\menu.ps1` makes the menu picture from our own film (`tools/film/`). The script needs a JDK, installed copies of Minecraft 26.3 and 26.4, and for 1.21.11 the files that Fabric Loom keeps after building a mod. `companion/driver/` only exists for tests.
- `access/`: the optional email approval service. Not part of the launcher.
- `website/`: the product website. Static files, no tracking. `tools\site.ps1` writes the release facts into it, and `tools\film.ps1` makes the film ([how](tools/film/README.md)).
- `tools/`: packaging, and scripts that test the app on a hidden desktop.
- `.toolchain/` and `target/` can be deleted. They are only needed for building.

GitHub runs the same tests and the same packaging script for every change to the code ([build.yml](.github/workflows/build.yml), [results](https://github.com/Luxisheresob/NorthstarClient/actions)). The three in-game mod files in `core/assets/` are the exception: they are compiled on a developer's computer, because that needs Minecraft's own files.

## Code signing policy

No version of NorthstarClient is signed yet. We have applied to SignPath Foundation, which has not accepted the project yet. The policy is on the [website](https://northstarclient.web.app/#signing).

Licence: [MIT](LICENSE).
