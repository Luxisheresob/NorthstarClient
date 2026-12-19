# Manual test checklist

Run this before each release, with an unpacked release zip. Set `NORTHSTAR_DATA_DIR` to an empty folder to keep your own data out of it. Results for 0.5.0 are in [TEST_REPORT.md](TEST_REPORT.md).

1. **Clean install.** Unpack the zip on a computer without Rust and start `NorthstarClient.exe`. The empty library appears and no administrator prompt is shown.
2. **Sign-in handoff.** The sign-in button works without any setup. The browser opens Microsoft's page, the code works, and the account's name appears. Cancel and an expired code both give a clear message. Sign out, remove the account, and check that `NorthstarLauncher` entries are gone from Windows Credential Manager.
3. **Create a profile.** Try a release, and a snapshot after switching snapshots on. An empty name cannot be created. Cancel an install, then start it again.
4. **Install a loader.** Create one Fabric and one Quilt profile. The profile shows the loader version.
5. **Install a mod.** Choose a mod with dependencies. Check the list of changes, install, switch it off and on, check for updates, remove it, and find it in the recycle bin.
6. **Import a resource pack.** Add a local zip with the file picker and by dropping it on the window. The file name and destination are shown first. Try a zip without `pack.mcmeta`: it is refused. Change the pack order.
7. **Launch.** The account is named before launch. Start the game, join a world, open a server, and quit. "Last played" changes. Start a version that needs a Java you don't have.
8. **Crash log.** End the game with an error (for example, remove a required dependency). The crash page explains it, and the copied text contains no user name or token.
9. **Updates.** Install an older version of a mod and update it. Say yes to "Tell you about new versions?" on the Library page. Check that Settings > Updates finds no newer version, and that an older launcher offers this one.
10. **Privacy.** Switch off all optional services. Discover says it is off, and profiles and launching still work. Restart and check that the choice was kept.
11. **Accessibility.** Use the app with only the keyboard, then with Narrator, a Windows contrast theme, animations off, and 160% text.
12. **Files.** Export a profile, import it again, delete it, and restore it from the recycle bin.
13. **Several mods at once.** In Discover, tick mods, search for something else, switch the source and tick more. The count and sources are right. Download them. In the profile, tick two and delete them: the question names both, the others and all configs stay.
14. **OneClient Curated.** The tab shows the disclaimer and the refresh date. Open a mod, follow "Open on Modrinth", and follow "Open official source" of an entry without a Modrinth project.
15. **Incompatible mod.** Add a local mod made for another Minecraft version. The list marks it as incompatible and says why.
16. **VulkanMod.** On a Fabric profile for a supported version (for example 26.1.2), review and switch. On a newer version without a release, the button stays disabled. Other profiles are unchanged.
17. **Vulkan failure.** Make the first start crash. The crash page names the renderer and "Go back to the previous renderer" restores the earlier mod list.
18. **Benchmark.** Run it twice with the same world and settings. The results compare, and the world and options are unchanged.
19. **Crash report.** Read the whole report on the crash page, then save it. It contains no user name, address or token.
20. **Backup and cache.** Back up a profile, restore it as a new one, and clear the cache. Profiles and mods stay.
21. **Email access.** Follow [ACCESS.md](ACCESS.md) with your own provider. A code arrives, a wrong code is refused, the administrator gets a link, and the person gets the outcome. Check the messages in the spam folder of two different mail services.
22. **Website.** Open it on a phone and with the keyboard only. The showcase plays quietly behind the name. "Watch the showcase" starts it again with sound, and the name steps aside until the launcher has appeared. Play, replay, sound, captions and skip work. With reduced motion on in Windows, a still sky fades to the launcher. Listen to the sound once, and try Firefox and Safari.
23. **Mods while you play.** On Fabric profiles for 26.4, 26.3 and 1.21.11, switch on the in-game mod screen and start the game. Open Mods from the pause menu, download a mod with a dependency and queue a removal. The mods folder stays the same until you close the game. Then the launcher says what it changed, and the next start has the new set. Use only the keyboard once. Join a server and check that the screen works the same. Queue a mod there and choose Restart now: the game closes, starts again with the mod and joins the same server. Do the same in a world of your own, and once with the button in the launcher window.
24. **Launcher closed.** With the game running, close NorthstarClient. The screen says so and lists the running mods. Start NorthstarClient again: the screen works again within a few seconds.
25. **Restore point.** Update a mod, then make the next start fail (for example, add a mod that needs something you don't have). The crash page lists the changes, and one click brings the old set back. Worlds and key binds are unchanged.
26. **Safe Mode.** Start a modded profile in Safe Mode. Minecraft's title screen shows no loader. Change an option and quit: the option is back to its old value, and the next normal start has all mods.
27. **Review mods.** After a failed start, review the mods, switch one off and start. Choose "Put the original list back", then try "Keep this list".
28. **Move a profile.** Export a profile with mods from Modrinth, a local mod and a resource pack. Import it on another computer. The check explains every item, and the settings and pack order match. Open the file as a ZIP: it contains no worlds, server list or account.
29. **Protection.** With the game running, try your usual overlay and recorder. Note which ones stop working while "Keep other programs out of the game" is on.
30. **See the stars.** Switch it on in the settings of a Fabric profile for 26.4, 26.3 or 1.21.11 and read what it says about memory. Open a world you know well from a high place: the land goes on past 32 chunks. Press the button in Options twice and watch the distance change. Join a server: the view is as far as the server sends. On a server that allows it, switch on Keep visited land in view and walk a long way: the land behind you stays. Go to the Nether and back: it starts again. Do the same with Sodium and Iris.
31. **Menu background.** Start a Fabric profile for 26.4. Swap the background with the button at the top right of the title screen, close Minecraft and start again: the choice is kept. Swap once with NorthstarClient closed and read the button's tooltip. Then switch the background off in the profile's settings: the button is gone.
