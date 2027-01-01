# Test report: NorthstarClient 0.5.6

1 January 2027, Windows 11. All 149 automatic tests passed. The games below are real Minecraft with Fabric, in demo mode on a hidden desktop (`NORTHSTAR_OWN_BADGE` in `core/examples/live_companion.rs`).

| Check | Result |
|---|---|
| The player's own star in the player list, and above the head in third person but not in first person | Passed in 26.4, 26.3 and 1.21.11 |
| Without a badge list, nobody else gets the star and nobody is looked up | Passed in 26.4, 26.3 and 1.21.11 |
| With a badge list on this computer: only the two made-up players with a valid proof get the star | Passed in 26.4, 26.3 and 1.21.11 |
| The same through the real list on the internet, with made-up players, and their entries removed afterwards | Passed in 26.4, 26.3 and 1.21.11 |
| The rules of the real list, tried from outside without signing in: reading or listing everything, wiping it, writing elsewhere, and entries with a wrong ID, time, size or field | All refused |

Not checked: two people with real accounts on a real server (the proofs of the made-up players are signed with a test key instead of Mojang's), and servers that replace the names in the player list with their own.

## NorthstarClient 0.5.5

31 December 2026, Windows 11. All 149 automatic tests passed. The games below are real Minecraft with Fabric, in demo mode on a hidden desktop (`NORTHSTAR_PRACTISE` in `core/examples/live_companion.rs`).

| Check | Result |
|---|---|
| Practice times: each of the 21 moves done with real items, and the right time, result and reason for a miss noted | Passed in 26.4, 26.3 and 1.21.11 |
| The practice screen with graphs and table, and the times at the side, in windows of 854x480, 1280x720 and 1920x1080 | Passed. One size for each version, and 854x480 in all three |
| The same 21 moves and the practice screen together with Fabric API, Sodium 0.8.15, Iris 1.10.8 and ImmediatelyFast 1.14.4 | Passed in 1.21.11 |
| Times, best times and the chosen key are still there after the game has closed | Passed in 26.4, 26.3 and 1.21.11 |

Not checked: a real server with another player, a crossbow cart that explodes, and spears and tridents, which are not timed.

## NorthstarClient 0.5.4

31 December 2026, Windows 11. All 148 automatic tests passed.

| Check | Result |
|---|---|
| The real OneClient list for Minecraft 26.4.1, 26.1.2 and 1.21.11 | Passed. PolyPlus is not offered, and 36 or 37 mods are marked because they need OneConfig |
| Four real Lunar Client profiles found, with their Minecraft version, loader, memory and number of mods | Passed |
| Two of them imported into a temporary folder: one with 50 mods of its own, one that uses Minecraft's folder | Passed. A known cheat client was left out, and a mod that looks like one was switched off |
| The first one started in demo mode on a hidden desktop | Passed. The interface was there after 26 s, no crash |

Not checked: joining a world or a server with an imported Lunar profile, Lunar profiles for other Minecraft versions than 1.21.11, and a computer with an older Lunar Client.

## NorthstarClient 0.5.3

22 December 2026, Windows 11. All automatic tests passed: the core, the launcher's own screens, and the code checker without warnings. The games below are real Minecraft with Fabric, in demo mode on a hidden desktop.

| Check | Result |
|---|---|
| "See the stars" and "Keep visited land" are gone from the Options page and are in Video Settings, next to the render distance | Passed in 26.4, 26.3 and 1.21.11 |
| See the stars switched off and on there, inside a world: the distance changes at once and the choice is saved | Passed in 26.4, 26.3 and 1.21.11 |
| The same two switches on the video page of Sodium 0.8.15, switched on and applied | Passed in 1.21.11 |
| Keep visited land with two connected games, switched in Video Settings | Passed in 1.21.11 |
| The menus and the window in other sizes, with the picture that uses less memory | Passed in 26.4, 26.3 and 1.21.11 |

Not checked: Sodium's page in 26.4 and 26.3. Its published source offers other mods the same interface.
## NorthstarClient 0.5.2

22 December 2026, Windows 11. The mod screen inside Minecraft was made much simpler. Real Minecraft 26.4, 26.3 and 1.21.11 with Fabric, in demo mode on a hidden desktop, against a fake Modrinth on the same computer (`core/examples/live_companion.rs`):

| Check | Result |
|---|---|
| Install two mods one after the other, one of which needs a third; undo and install again; the rest of the list appears while scrolling; install from the second page; remove, undo, remove; a resource pack used at once; inside a world; launcher closed and open again; the mods in place after a restart; a question before removing what another mod needs | Passed in all three versions |
| A window of 640 x 480 | Passed in 26.3 |
| "Restart now" back into the same world with the new mods, and onto a server address | Passed in 26.4 |

The flat look of the title screen, options and pause menu came afterwards. The table's first row was run again in 26.3 and 1.21.11, and the swap to Minecraft's own look and back, remembered after a restart, in 26.4 and 1.21.11. All passed. Not checked: the menus together with Mod Menu or Essential. The two switches in Options then moved from the corners into a row of the page. The swap check was run once more in all three versions and passed, and the row is in place in each.

**Updating inside the launcher:** two test builds, 0.5.2 and a made-up 9.9.9, that differ from the real ones only in the address of the server and the key, on a hidden desktop. The old one found the update, downloaded and checked it, replaced itself, closed, and the new one opened after 5 seconds and removed the old file. Passed. Automatic tests cover a damaged download, a program that does not start, a program with another version, and files of somebody else in the same folder: each time the old version stayed as it was. Not checked: an update from the real website, because there is no newer version yet, and an antivirus program that stops the new file.

In one run in 1.21.11, while two other games ran, the test pressed Install before the new search results had arrived, so it installed the mod that was still listed there. Run alone, it passed. Not checked: the new screen with the real Modrinth, and replacing an installed version from inside the game.

# Test report: NorthstarClient 0.5.1

22 December 2026, Windows 11. All 11 test programs passed, clippy had no warnings, and the package was built.

| Check | Result |
|---|---|
| An instance of the Modrinth App with 141 loaded mods, imported and started in demo mode, hidden | Passed. The game's interface was there after 27 s, no crash |
| An instance of OneClient with 416 loaded mods, the same way | Passed. The interface was there after 150 s, no crash |
| An instance that stops in OneClient itself with "Incompatible mods found!" | The copy stops with the same message. The import now says so beforehand |
| Worlds and servers listed for three real profiles | 7, 1 and 2 found, each list in under 2 ms |
| Website at 1440, 1100 and 375 pixels: no errors, no sideways scrolling; every link inside the site has its target | Passed |

Not tried: starting straight into a world or server from the new cards with a signed-in account (tests go up to the sign-in), and the Discord status on a real Discord profile.
### The look inside Minecraft, 22 December 2026

Real Minecraft 26.4, 26.3 and 1.21.11 with Fabric, in demo mode on a hidden desktop (`core/examples/live_companion.rs`), against a fake Modrinth on the same computer. After the mod screen and the pause menu got the night look, the whole mod screen check was run in all three versions and passed: search, choose across pages, download, review, remove, a resource pack used at once, inside a world, with the launcher closed and open again, and the mods in place after a restart. After the last change, which only coloured the label of the open tab, the whole check was run again in 26.4, a short one in 26.3 and 1.21.11 (640 x 480 in 26.4 and 1.21.11), and the swap to Minecraft's own menus in 1.21.11. All passed. No game window appeared on the user's desktop. Not checked: other mods' screens inside a world, whose buttons now get the night look too.

# Test report: NorthstarClient 0.5.0

## Keep visited land in view, 19 December 2026

Two real, hidden games on one computer. The first opened its world to the second over 127.0.0.1, so for the second it was a server. The server sent 8 chunks, and See the stars was on with a memory limit of 8 GB.

| Step | 26.4 | 26.3 | 1.21.11 with Sodium, Iris, Lithium and FerriteCore |
|---|---|---|---|
| 34 chunks further on, the land from the start is still in view | Passed | Passed | Passed |
| The server changes that land meanwhile: the game keeps showing it as it was last seen | Passed | Passed | Passed |
| Switched off in Options: the view is what the server sends, nothing is kept. Switched on again | Passed | Passed | Passed |
| Back at the start: the change is there, and the land on the way stayed | Passed | Passed | Passed |
| Moved 60 chunks at once: still in view. At 75 chunks, what is too far is gone and the rest stays | Passed | Passed | Passed |
| Moved 400 chunks and back: nothing old is left | Passed | Passed | Passed |
| See the stars switched off in Options: visited land goes too | Passed | Passed | Passed |
| To the Nether and back: nothing comes along, and new land is kept there too | Passed | Passed | Passed |

The checks of the menu background (8 steps) were run again in all three versions, and See the stars in an own world in 1.21.11. All passed.

Not tried: a public server, long sessions with the memory nearly full, and shaders.
## See the stars, 19 December 2026

The same world in real, hidden games, seen from 190 blocks up in a window of 1280 by 720. One computer: Ryzen 7 7800X3D, 32 GB of memory, RTX 5060 Ti. The frames per second are what this computer showed and no promise for another.

| | 26.4 | 26.4, less memory | 26.3 | 1.21.11 with Sodium, Lithium and FerriteCore | 1.21.11 with the same and Iris |
|---|---|---|---|---|---|
| Memory limit | 5 GB | 6 GB | 8 GB | 8 GB | 4 GB |
| Distance | 64 | 48 | 64 | 64 | 32 |
| Chunks shown at the end | 13,881 | 7,985 | 13,881 | 13,881 | 3,532 |
| Time until then, with new land | 160 s | 135 s | 160 s | 316 s | not measured |
| Memory in use | 4.2 GB | 3.9 GB | 5.4 GB | 2.8 GB | not measured |
| Frames per second at rest | 163 | 205 | 130 | 147 | not measured |
| Switched off and on in the game's Options | not tried | Passed | Passed | Passed | Passed |
| Minecraft's own render distance kept, the switch saved | Passed | Passed | Passed | Passed | Passed |

The 5 GB run was made before the memory rules were set. They give 64 chunks from 8 GB, 48 from 6 GB and 32 below that. The first try in 26.4 ended the game after about a minute, because Minecraft's list of waiting work had no place for anything further away. The mod now makes that room. The test games asked a server for 32 chunks, not more. The view on a real server was not tried, and neither were shaders.

Afterwards the restart check, the checks of the menu background (8 steps) and the whole mod screen (34 steps) were run again in all three versions. All passed.
## Restart with the new mods, 19 December 2026

Real Minecraft 26.4, 26.3 and 1.21.11 with Fabric 0.20.1 and Java 25, in demo mode on a hidden desktop (`NORTHSTAR_AGAIN=1` with `core/examples/live_companion.rs`). The mods came from a mock server on the same computer, and a developer tool took the place of the launcher window.

| Step | 26.4 | 26.3 | 1.21.11 |
|---|---|---|---|
| In a world: choose mods, download, Restart now, Keep playing, Restart now again | Passed | Passed | Passed |
| The game saved the world and closed by itself, and the queue was applied | Passed | Passed | Passed |
| The next start opened the same world without a press, with the new mods loaded | Passed | Passed | Passed |
| A start with a server address connected to that address without a press | Passed | Passed | Passed |
| The launcher asks the game to close, as its own button does | Passed | Passed | Passed |

The checks of the menu background (8 steps), the whole mod screen (34 steps) and the smallest window were run again in all three versions. All passed. After the last change, which only moved a message in the smallest window, just that window was checked again. `cargo test`: **124 passed, 0 failed, 2 ignored**. `cargo clippy --workspace --all-targets`: no warnings.

The server was only an open connection on the same computer that noted the call. **Not run:** the way back to a real multiplayer server, and the whole way through the launcher window with a real account.

Found this way and fixed: the launcher asked the game to close with a Windows tool, but the request only reached small windows that Windows itself puts into the game. The benchmark uses the same call. It was not run again. Also fixed: right after switching from mods to resource packs, the old list could still be ticked for a moment, and the review then refused the choice.

16 December 2026, Windows 11 Home (build 26300). `cargo test --workspace`: **111 passed, 0 failed, 1 ignored**. `cargo clippy --workspace --all-targets`: no warnings.

| New tests | What they cover |
|---|---|
| Restore points | Files, configs, pack order, version and loader come back; worlds and other options stay; going back can be undone; a file in use stops the change before it starts; a rollback that was cut off is finished; a changed restore point is noticed; old points are cleared |
| Safe Mode and review | Mod files untouched, options given back, order of suspects, the original list stays until the player decides |
| Export and import | Settings and lists arrive; removed, foreign, unverifiable and incompatible files are explained and left out; no accounts, server list or worlds in the file; worlds only on request |
| Cheat client check | Known clients by code, by ID, inside another mod and as an add-on; harmless mods with similar names pass; allowing counts for one exact file only |
| Closed game process | Windows refuses another program write, thread, copy and full access; the launcher can still measure and end the process |
| Interface (off-screen) | Crash page with one-click return, Rescue tab, Safe Mode dialog, review, blocked client, import check |

The files that stand for cheat clients are made for the tests. They have the same folder names but contain no cheat. **No real cheat client or injector was downloaded or run.**

## With the real game

Minecraft 1.21.11 with Fabric 0.20.1 and Java 25, in demo mode on a hidden desktop (`core/examples/live_rescue.rs`).

| Step | Result |
|---|---|
| Start with a mod that needs a missing mod | Fabric showed its error. The mod was listed first, with the reason. Going back was offered as "Take out Broken 1" |
| Safe Mode | Minecraft ran for 35 seconds. The log does not mention Fabric. Options and mod files were the same afterwards |
| Go back, start normally | Fabric loaded the earlier mods and ran for 35 seconds |
| Ask Windows for write access to the game, as an injector does | Refused with the protection on, granted with it off |
| In-game mod screen with the protection on | Every step of the 0.4.0 table was run again in 1.21.11, with a mock server in place of Modrinth. All passed. 26.3 was not run again |

Found this way and fixed: Fabric's error window can stay open for minutes, and a start like that would have counted as one that worked.

| Not run | Why |
|---|---|
| A start through the launcher window with a real account | Needs an approved client ID. The same parts were run by the check above |
| A real injector, overlays and recorders | Not installed, and cheat software was not downloaded on purpose |
| A check of many popular mods for false alarms | Only a few files were looked at. A wrong alarm can be overruled per file, except for known clients |
| Moving a profile between two real computers | Tried between two data folders on one computer, with a mock server in place of Modrinth |

## Website and showcase

Looked at in Chromium (the preview browser and Edge) with a local server.

| Check | Result |
|---|---|
| Length of all four video files | 30.000 seconds each |
| Showcase played from start to end on the page | Ended at 30 s beside the name, no video error |
| Watch, play, pause, replay, sound, captions, skip | Each did what it says. After "Watch the showcase" the keyboard focus is on Pause |
| The second video format (MP4) and the phone versions | Opened and played for a second |
| Brightest picture | Average 162 of 235, at 26.3 s. No white flash |
| Windows 1600, 1366 × 620, 1060, 834 and 375 pixels wide | Nothing cut off or overlapping after three fixes |
| Less motion asked for | A still sky, then a fade to the launcher |
| `site.ps1 -DownloadUrl` with today's unsigned build | Refused, page unchanged |

**Online, 2026-12-16:** published at https://northstar-launcher.web.app, its first address. All 22 files match the local ones by SHA-256, the headers from `firebase.json` arrive, a wrong address gives the 404 page, and http moves to https. The film played to its end on the preview address with the same files, with no errors, no cookies and no requests to other hosts.

**Not run:** Firefox, Safari, a real phone, a screen reader. Nobody has listened to the sound; only its levels were measured.

The limits named in the earlier reports still apply.

---
# Earlier report: NorthstarClient 0.4.1

16 December 2026, Windows 11 Home (build 26300). `cargo test --workspace`: **99 passed, 0 failed, 1 ignored** (the live interface test). `cargo clippy --workspace --all-targets`: no warnings. The new test checks that the in-game mod for each Minecraft version is the right one and belongs to this release.

The in-game mod screen now also works with Minecraft 1.21.11. Every step in the table of the 0.4.0 report below was run again in both versions with the final files, again with a mock server in place of Modrinth. All steps passed. The smallest window was tried in 1.21.11 shortly before the last change to the labels on the cards.

**One difference:** 1.21.11 normally runs with Java 21, which was not on the test computer. The check used Java 25 instead. The launcher itself chooses Java 21 and downloads it from Mojang if it is missing. That combination was **not run** with the in-game screen.

**Signing:** the program is not signed, because there is no certificate. `tools\sign.ps1` was tried with a throwaway certificate that Windows does not trust: the signature and time stamp were written, and the scripts refused the result as they should. Signing with a trusted certificate was **not run**.

The list of things that were not run for 0.4.0 still applies.

---
# Earlier report: NorthstarClient 0.4.0

16 December 2026, Windows 11 Home (build 26300). `cargo test --workspace`: **98 passed, 0 failed, 1 ignored** (the live interface test). `cargo clippy --workspace --all-targets`: no warnings.

| Set | Result | New in this version |
|---|---|---|
| Core unit tests | 31 passed | The private channel: wrong process, wrong key, a request before the greeting, an endless request, a name that is taken, closing |
| Core integration tests | 21 passed | |
| Feature tests | 16 passed | |
| Pending changes | 12 passed | Queue, cancel, replace, apply, rollback after a failure, recovery after an interruption, using a pack at once, and the questions the in-game screen asks |
| Access service | 8 passed | |
| Interface tests (off-screen, mock network) | 10 passed, 1 ignored | Removing and adding while a stand-in for the game runs, then applying when it closes |

## In-game mod screen in a real game

Minecraft 26.3 with Fabric 0.20.1 and Java 25, in demo mode on a hidden desktop. The run used the real companion, channel, queue and game, and a developer tool in place of the launcher window. **Mods, packs and lists came from a mock server on the same computer.** A test mod called the screens' own mouse functions and took pictures, which were looked at.

| Step | Result |
|---|---|
| Button on the title screen and in the pause menu of a world | Shown, and opens the screen |
| Select on two pages and in another search, review, download four mods | Progress shown, all four pending. The mods folder did not change while the game ran |
| Queue a removal | Pending. The file stayed until the game had closed |
| Download a resource pack and choose "Use now" | Minecraft reloaded, and a text from the pack appeared in the pause menu |
| OneClient Curated | Listed with its own label |
| Close the channel and open it again | "Launcher closed, view only" with the running mods, then back to normal |
| Close the game, then start it again | Four mods added and one removed. Minecraft loaded exactly the new set |
| Smallest window (320 by 240 units) | Nothing overlaps. Pending changes have their own tab |

Faults found this way and fixed: presses in the lists did nothing, because Minecraft 26.3 numbers the mouse buttons differently; and an open connection was still answered after the launcher had closed the channel.

| Not run | Why |
|---|---|
| In-game screen started by the launcher window's own Play button | Needs a sign-in, and so an approved client ID |
| In-game screen with the real Modrinth, on a multiplayer server, or together with other interface mods | Not tried |
| The keyboard alone in the in-game screen, and Narrator | Not tried |
| Microsoft sign-in, online play, benchmark with a real game, sending real email | As before |
| Manual checklist, items 13 to 24 | Not done by hand |

---
# Earlier report: NorthstarClient 0.3.0

15 December 2026, Windows 11 Home (build 26300). `cargo test --workspace`: **81 passed, 0 failed, 1 ignored** (the live interface test). `cargo clippy --workspace --all-targets`: no warnings.

| Set | Result | New in this version |
|---|---|---|
| Core unit tests | 27 passed | Address of the access service |
| Core integration tests | 21 passed | |
| Feature tests | 16 passed | Batches with incompatible, clashing and missing items; a damaged download installs nothing; deleting several; old CurseForge entries are local files and cause no contact |
| Access service | 8 passed | Expiry, single use, guessing, limits, equal answers, admin page, secrets in files, missing mail settings |
| Interface tests (off-screen, mock network) | 9 passed, 1 ignored | Selection across searches and sources, keyboard selection, batch install and delete; email confirmation against the real service code |

| Check | Result |
|---|---|
| Access service in development mode, in a browser | Request, approval link, outcome, admin sign-in and list worked. Messages went to the preview folder |
| Website in a browser, 1440 and 375 pixels wide | All three pages read and nothing was cut off |
| Packed release program | Started with an empty data folder on a hidden desktop. Library, Accounts ("not available in this build") and Updates (0.3.0) were read through Windows UI Automation. Closed with exit code 0. Playing, installing and Discover with a profile were not tried in this program |
| Sending real email | **Not run**: no mailbox or provider exists |
| Website with a screen reader or in other browsers | **Not run** |
| Batch download from the real Modrinth | **Not run** in this version, only against the mock server |
| Microsoft sign-in, online play | **Not run**: needs an approved client ID |
| Benchmark with a real game | **Not run** |
| Manual checklist, items 13 to 22 | **Not done** by hand |

Two faults were found and fixed: the curated list fetched the same file twice, and a later error could hide the first one.

---
# Earlier report: NorthstarClient 0.2.0

15 December 2026. Testing was ended early at the owner's request. **There was no complete test run of the final code.**

| Set | Last result | Note |
|---|---|---|
| Core unit tests | 27 passed | Small changes to the benchmark and curated list came later |
| Core integration tests | 21 passed | Same |
| Feature tests (providers, curated list, VulkanMod, shaders, backup, cache, benchmark setup) | 13 passed, 1 failed | The failure was the order of categories in the curated list. It was fixed, but the test was not run again |
| Interface tests (off-screen, mock network) | 7 passed, 1 ignored | Afterwards one sentence on the Benchmark page changed |

Live checks:

| Check | Result |
|---|---|
| OneClient public list and Modrinth | Read for 26.4 (120 entries) and 26.1.2 (147 entries); 1.20.1 correctly reported as not covered |
| Graphics check | Found both graphics cards of the test computer and their Vulkan versions |
| VulkanMod 0.6.8 on Minecraft 26.1.2 | Installed, Sodium switched off, game loaded its resources in demo mode. About four minutes after the test should have asked the game to close, it was still open, and the run was stopped. The cause is unknown, and the benchmark uses the same way of closing. Undo is tested only with mock files |
| Benchmark with a real game | **Not run** |
| CurseForge with a real key | **Not run**: no approved key available. Tested against a mock server only |
| Microsoft sign-in, online play | **Not run**: needs an approved client ID |
| Clippy, the live interface test and starting the 0.2.0 release program | **Not run** for 0.2.0 |
| Manual checklist, items 13 to 20 | **Not done** by hand |

---
# Earlier report: NorthstarClient 0.1.0

15 December 2026, Windows 11 Home (build 26300), Rust 1.100.1 (`x86_64-pc-windows-gnu`), GCC 16.2.0.

## Automated tests

```powershell
. .\env.ps1
cargo test --workspace
```

**43 passed, 0 failed, 1 ignored** (the live test below).

| Set | Result | Covers |
|---|---|---|
| Core unit tests | 18 passed | JVM and memory rules, Java choice, mod config editing, HTTPS host list, hiding personal details, signed updates, mod update choice, Windows Credential Manager |
| Core integration tests (local mock network) | 21 passed | Version metadata, compatibility, dependencies, path checks, archive checks, install and repair, download cancellation, corrupt and redirected downloads, profile isolation, settings persistence, update rollback, pack export and import, sign-in and its error messages, recycle bin, services that are switched off |
| Interface tests (drawn off-screen, mock network) | 4 passed | Create a profile, find, review, install and switch off a mod; privacy switch; keyboard navigation; every screen in five variants (normal, 760×520, high contrast, 160% text, 2560×1440) with all controls named and inside the window |

`cargo clippy --workspace --all-targets`: no warnings. Three layout rules are switched off in `Cargo.toml`.

## Live tests

| Test | Result |
|---|---|
| Interface with the real Modrinth service: `$env:NORTHSTAR_LIVE_DATA = '<data folder>'; cargo test -p northstar --test ui -- --ignored live` | Passed: search, images, project page, update check, mod configs, logs |
| Minecraft 26.4, Fabric 0.20.1, Sodium, Mod Menu and their two dependencies | Started: window created, resources loaded, sound started. The first install took 52.5 s |
| Minecraft 26.4, Fabric 0.20.1, no mods | Still running after 35 s, then closed by the test |
| Minecraft 1.21.1, Quilt 0.30.2 | Still running after 45 s, then closed by the test. Java 21 was downloaded automatically |
| Minecraft 1.8.9 | Still running after 30 s, then closed by the test. It used Mojang's Java 8 |

The game starts used Minecraft's demo mode through a developer tool that is not part of the app:
`cargo run -p northstar-core --features smoke-test --example launch_smoke -- <data folder> <version> <vanilla|fabric|quilt> <seconds> [mods]`.
They prove that installation, Java and the start command work. They do not prove that signed-in play works. They ran before the last changes (mod update choice, log page, text layout), which do not touch installing or launching.

## Release package

```powershell
.\tools\package.ps1
```

The zip was unpacked into an empty folder and `NorthstarClient.exe` was driven through Windows UI Automation with an empty data folder, and then with existing profiles. Both ran to the end and closed with exit code 0. For these runs, PATH held only Windows' own folders.

Screenshots from the hidden test desktop were blank. The release program's drawing was therefore checked by eye only once, on a visible screen, with an earlier build of the same day. The other screens were checked in the off-screen images.

## Manual checklist

Numbers refer to [MANUAL_TESTS.md](MANUAL_TESTS.md).

| | Area | Status |
|---|---|---|
| 1 | Clean install | Passed with an empty data folder on the development computer. **Not tested** on a second computer |
| 2 | Sign-in handoff | Passed: setup message, disabled button. **Not tested:** a real sign-in, because no client ID approved by Mojang is available. The protocol is tested only against a mock server |
| 3 | Create a profile | Passed in the interface tests (mock network). **Not tested:** by hand |
| 4 | Install a loader | Passed live for Fabric and Quilt with the developer tool |
| 5 | Install a mod | Passed in the interface tests, and live with the developer tool |
| 6 | Import a resource pack | Archive checks pass in the core tests. **Not tested:** the Windows file picker and drag and drop |
| 7 | Launch | Passed in demo mode. **Not tested:** the app's own Launch button with an account, and multiplayer, because both need a sign-in |
| 8 | Crash log | Passed with sample logs. **Not tested:** a real crash |
| 9 | Updates | Passed: live mod update check; signature checks in the core tests. **Not tested:** a launcher update, because there is no release server |
| 10 | Privacy | Passed, in the interface tests and in the packaged program |
| 11 | Accessibility | Passed: keyboard, control names, contrast, large text in the interface tests. **Not tested:** Narrator |
| 12 | Files | Passed in the core tests: export, import, recycle bin. **Not tested:** by hand |

## Name change and security check, 16 December 2026

- Renamed from Northstar to NorthstarClient. The data folder and the entries in Windows Credential Manager keep the old name, so profiles and sign-ins stay.
- 114 automated tests passed on the developer's computer after the change; 2 are skipped on purpose.
- All 488 packages in `Cargo.lock` were compared with the OSV database: no known holes. Three Linux-only packages are marked as unmaintained and are not part of the Windows program.
- The whole history was searched for keys and tokens: none found.
- Changed: the account list and the key of the in-game screen are encrypted by Windows, Windows tools are started by their full path, and the access service warns its administrator about guessing.
- **Not run:** a check by an independent security tester.
- NorthstarClient's own app registration is built in. Microsoft's service answered it with a sign-in code. **Not run:** a complete sign-in with a real account, because Mojang's approval was requested on 16 December 2026 and is still open.

## First real sign-in, 18 December 2026

- Mojang approved the app registration. This replaces the older notes above that say a client ID is missing.
- A complete sign-in with a real account worked. The account list on disk was not readable as text, and the sign-in was in Windows Credential Manager.
- The launcher window's own Play button started Minecraft 26.4 with Fabric 0.20.1 and that account. The game's log contained no sign-in token. Its one error message was about a missing file of an Epic Games overlay.
- The game connected to a server and received its chat. The only other error messages were about player heads that the server sent without a valid signature.

## Menu background, 18 December 2026

Windows 11 Home (build 26300). `cargo test --workspace`: **117 passed, 0 failed, 2 ignored**.

Real Minecraft 26.4, 26.3 and 1.21.11 with Fabric 0.20.1, in demo mode on a hidden desktop (`core/examples/live_companion.rs`), with a mock server in place of Modrinth. Java 25 was used for all three, although 1.21.11 is made for Java 21.

| Step, in each version | Result |
|---|---|
| First start of a new profile | The night sky is behind the title screen and Options. There is no Mods button, because that screen is off |
| Press "Menu: NorthstarClient" | Minecraft's own background is back at once |
| Close and start again | Still Minecraft's own background. The choice was saved in the profile |
| Press "Menu: Minecraft" | The night sky is back |
| Every step of the in-game mod screen check | Passed. For 26.4 this was the first time |
| Pause menu and a world | Look as Minecraft made them |
| Sway and flaring stars, added afterwards | Seen in pictures taken 2.6 seconds apart. 26.4 ran at 3840 x 2160, the others at 1280 x 720 |
| Player badge, 19 December 2026. Not offered in this version | Real games of 26.4, 26.3 and 1.21.11 with six made-up players and a badge list on this computer: the two with a valid proof get the badge by their name and in the player list; a key that Mojang did not sign, the entry of someone else, a copied public key and a player without an entry do not. Nobody is looked up in a single-player world. Not tried yet: the list on the internet, a real account, and two people on a real server |
| Buttons and sliders with the nebula look | Seen on the title screen and in Options, normal, switched off and chosen. After the swap Minecraft's own are back. A real mouse was not used |

| Not run | Why |
|---|---|
| The background together with other mods that change the title screen | Only tried without them |
| Swapping while the launcher is closed | The message for it was not looked at in a real game |
