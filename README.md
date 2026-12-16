# NorthstarClient

A Minecraft Java launcher and client manager for Windows 10 and 11 (64-bit). Every profile is a separate installation with its own version, mods, packs, settings and worlds.

NorthstarClient is an independent project with its own code and artwork. **It is not an official Minecraft product and is not approved by or associated with Mojang or Microsoft.** "NorthstarClient" is a working title.

## Start it

1. Unpack `dist/NorthstarClient-0.5.0-windows-x64.zip` anywhere and run `NorthstarClient.exe`. No installer or administrator rights are needed.
2. The program is not code-signed, so Windows SmartScreen may warn about an unknown publisher.
3. Create a profile. You can set up profiles, mods, packs and settings and download the game files straight away.
4. **Playing needs a Microsoft sign-in, which you have to set up once** (next section).

### Set up Microsoft sign-in

Microsoft requires each launcher to use its own registered app, and Mojang has to approve that app. No client ID is included, so until you add one, NorthstarClient says that sign-in is not set up.

1. In [Microsoft Entra](https://entra.microsoft.com/#view/Microsoft_AAD_RegisteredApps/ApplicationsListBlade), register an app for **personal Microsoft accounts** and turn on **Allow public client flows** under Authentication.
2. Ask Mojang to approve its client ID: <https://aka.ms/mce-reviewappid>. Without approval, Minecraft's service refuses the last step of the sign-in.
3. Enter the client ID in Settings > Accounts. It is an identifier, not a secret.

You then sign in on Microsoft's website with a short code. NorthstarClient never asks for your password. It launches only accounts for which Minecraft's service confirms ownership of the Java Edition.

## What it does

| Area | Features |
|---|---|
| Library and profiles | Create, rename, edit, duplicate, back up and restore (always as a new profile), export and import (`.mrpack`, with settings and lists), delete to the recycle bin. Releases first, snapshots optional and labelled. Fabric and Quilt. |
| Launching | Official Mojang files with checksums, the right Java for each version (found, chosen, or downloaded from Mojang into NorthstarClient's own folder), memory limit, checked JVM arguments, repair. |
| Discover | Two separate sources: **Modrinth** and **OneClient Curated** (a public community list; mods are installed from Modrinth). Mods, resource packs, shaders and Modrinth modpacks, with licence, size, dependencies, change notes and a link to the official page. Several can be selected and installed together. Every change is listed before it happens. |
| Mods, packs, shaders | Switches, compatibility and conflict notes, updates, removal to the recycle bin, pack order, local `.jar` and `.zip` files after a safety check. |
| While you play | An optional in-game mod screen (Fabric on Minecraft 26.3 and 1.21.11). Changes made while the game runs wait for a restart. |
| Performance | Renderer choice per profile, including VulkanMod with checks and one-click undo, Minecraft's own OpenGL or Vulkan choice (26.2 and newer), graphics presets, memory, optional benchmark. |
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

**Import** asks Modrinth about every file before anything is created, and lists what will be added, what is no longer available, what is made for another version, and what is blocked. Items that don't fit are left out unless you decide otherwise. An import always creates a new profile.

### Cheat clients and injectors

- NorthstarClient recognises Prestige Client, Meteor, Wurst, LiquidBounce, BleachHack and some others by the code in their files, also under another name or inside another mod. It does not install them and does not start a profile that contains one. It offers to switch the file off, and deletes nothing.
- A file with at least four typical cheat functions is stopped as well, but you can look at it and allow that exact file.
- **Keep other programs out of the game** (Settings > Game, on at first) closes the Minecraft process to other programs, which is how injectors such as Prestige Client's put their code into it. Overlays and recorders that work from inside the game, such as OBS game capture, may stop working. Use window capture instead, or switch it off.

This has limits. New or disguised clients can be missed, a program that runs as administrator can get around it, and it is not an anti-cheat for servers. Everything happens on your computer, and nothing is reported to anyone.

### Mods while you play

Switch on **In-game mod screen** in a profile's settings. It works with **Fabric on Minecraft 26.3 and 1.21.11 only** so far, and is off at first. NorthstarClient then starts the game with a small mod of its own, which adds a "Mods" button to the pause menu and the title screen. The mod is not copied into your mods folder.

- Find mods, resource packs and shaders on Modrinth or in the OneClient Curated list, read their details, and tick several across searches and pages. Before anything is queued, a page lists every file with its version, size and reason.
- **Mods are never loaded or unloaded while Minecraft runs.** New files are downloaded and checked now and wait in the profile's `pending` folder. Removed files stay until the game has closed. NorthstarClient then makes all changes together, keeps the old files in the profile's `backups` folder, and puts everything back if one step fails.
- Resource packs can be used at once. Minecraft reloads them itself. The list of pending changes offers "Use now" for them.
- If the launcher is closed, the screen says so and still lists the mods that are running.
- The same queue works from the launcher window for every version: what you add or remove while the game runs waits until it closes.

The screen talks to the launcher through a Windows named pipe, not a network port. Only your Windows user can open it, Windows refuses connections from other computers, and the launcher answers only the game process it started, which also has to know a random key. The mod sends nothing to game servers and takes nothing from them. Like any program you run, another mod in the same game could misuse this channel, so add only mods you trust.

### Launcher access

Optional, and not active in this build. A project that runs its own server can let people ask for access by email, see [docs/ACCESS.md](docs/ACCESS.md). It never replaces the Microsoft sign-in.
### OneClient Curated

This tab reads the public bundle list in [Polyfrost's GitHub repository](https://github.com/Polyfrost/DataStorageV2). NorthstarClient is not affiliated with or endorsed by Polyfrost or OneClient, and contains none of their files or artwork. Entries without a Modrinth project only link to their official source.

### VulkanMod

Optional, per profile and experimental. It may make the game faster or slower. NorthstarClient offers it only if a release exists for exactly your Minecraft version and loader, checks the graphics card, lists known conflicts, and calls everything else "not verified". It can work on a copy of the profile, and it always keeps the earlier mod list for one-click undo.

### Benchmark

Experimental: it has not completed a run with a real game yet. It plays a temporary copy of a world with fixed settings and reads the frames per second that Minecraft 26.1 and newer report. That is one value per second. Frame-time percentiles need a recording from Intel's PresentMon, which you can add to a result.

## Limitations

**Not implemented yet**

- Forge and NeoForge. Their installers run their own programs during setup, which needs separate, careful work.
- The in-game mod screen for other versions than 26.3 and 1.21.11, and for Quilt.
- An in-game HUD or FPS overlay. Apart from the optional mod screen, NorthstarClient draws nothing inside the game. It shows the memory and processor use of the running game in its own window; F3 shows frames per second.
- Launcher updates. The signed update check is built, but no release server exists, so it is switched off. See [docs/RELEASING.md](docs/RELEASING.md).

**Good to know**

- A real Microsoft sign-in and online play have not been tested, because that needs an approved client ID. See [docs/TEST_REPORT.md](docs/TEST_REPORT.md).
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
- `companion/`: the in-game mod screen, in Java. `tools\companion.ps1` compiles it into `core/assets/`, once for each supported Minecraft version. The sources are written for 26.3, and `companion/versions/` lists the names that differ in others. The script needs a JDK, an installed Minecraft 26.3, and for 1.21.11 the files that Fabric Loom keeps after building a mod. `companion/driver/` only exists for tests.
- `access/`: the optional email approval service. Not part of the launcher.
- `website/`: the product website. Static files, no tracking. `tools\site.ps1` writes the release facts into it, and `tools\film.ps1` makes the film ([how](tools/film/README.md)).
- `tools/`: packaging, and scripts that test the app on a hidden desktop.
- `.toolchain/` and `target/` can be deleted. They are only needed for building.

GitHub runs the same tests and the same packaging script for every change to the code ([build.yml](.github/workflows/build.yml), [results](https://github.com/Luxisheresob/NorthstarClient/actions)). The two in-game mod files in `core/assets/` are the exception: they are compiled on a developer's computer, because that needs Minecraft's own files.

## Code signing policy

No version of NorthstarClient is signed yet. We plan to apply to SignPath Foundation, which has not reviewed or accepted the project. The policy is on the [website](https://northstarclient.web.app/#signing).

Licence: [MIT](LICENSE).
