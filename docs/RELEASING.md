# Releasing NorthstarClient

## Sign the program

Without a signature, Windows shows "Unknown publisher", and SmartScreen or an antivirus program may stop the download. A signature names the publisher and proves that nobody changed the file. It does not say that the program is harmless. **New programs can still get a SmartScreen warning after signing**, until enough people have downloaded them. Always sign with the same identity, so that later versions inherit the trust. Expensive EV certificates no longer skip this.

Only an authority that checked your identity can issue a certificate that other computers trust. A self-made one does not help: Windows blocks it for everybody else. Looked up on 16 December 2026:

| Way | Cost | Who can use it | Shown as publisher |
|---|---|---|---|
| [Azure Artifact Signing](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart) (Microsoft) | About $9.99 a month | Individuals in the USA and Canada. Organizations also in the EU, the UK and some other countries | Your legal name |
| [Certum Open Source, in the cloud](https://shop.certum.eu/open-source-code-signing-on-simplysign.html) | €49 for one year | Developers of open-source programs | Your name. Certum checks who you are |
| [SignPath Foundation](https://signpath.org/terms) | Free | Open-source projects that already have a release. Needs a public repository, an automatic build there, two-step sign-in, and a "Code signing policy" on the website | SignPath Foundation |
| [Microsoft Store](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) | Free | Worldwide, but the program has to be repacked as MSIX and pass Microsoft's review. Not prepared | Microsoft signs it. No SmartScreen warning |

From the UK, an individual can't use Azure. For Certum, [these are needed](https://support.certum.eu/en/code-signing-required-documents/): a photo ID, a utility bill in your name, and the address of the public project, which has to show clearly that you run it. The certificate names you with the words "Open Source Developer", and it is withdrawn if it is used for software that is sold.
Keep the private key with the signing service or on its token. Never put it, its password or a PIN into this folder.

**With a certificate in the Windows store** (Certum: sign in to SimplySign Desktop first):

```powershell
.\tools\sign.ps1                          # shows the thumbprint
.\tools\package.ps1 -Thumbprint <thumbprint>
```

**With a signing service** that signs a file itself (Azure, SignPath): run `tools\package.ps1`, let the service sign `target\release\NorthstarClient.exe`, then pack the result with `.\tools\package.ps1 -Signed <signed NorthstarClient.exe>`.

**SignPath** signs only what GitHub built, not a file from your computer. `.github/workflows/build.yml` runs the tests and `tools\package.ps1` for every change to the code. To get the zip of a run, open Actions > Build > Run workflow and tick "Keep the zip". It is not signed, and anyone who is signed in to GitHub can download it for 14 days. Still open for the application: two-step sign-in on the GitHub account, a first release, and a decision by SignPath about the two files in `core/assets/`, which can't be built at GitHub because that needs Minecraft's files.

Both ways refuse a signature that Windows does not accept. If an antivirus program still reports the signed file, send it to the maker as a false alarm. For Microsoft Defender that is <https://www.microsoft.com/en-us/wdsi/filesubmission>.

## Launcher updates

When a player has agreed, the launcher reads `https://northstarclient.web.app/release.json` at start-up. The file says which version is the newest, and it is signed (Ed25519). The launcher knows only the public half of the key (`PUBLIC_KEY` in `core/src/updates.rs`). It refuses a file without a valid signature, a download from any host that is not in `RELEASE_HOSTS`, and a zip with the wrong size or checksum. When the player presses **Update now**, it downloads the zip, unpacks the program next to the running one, asks it for its version (`--version`), renames the running program to `NorthstarClient.old.exe`, puts the new one in its place and starts it. If any step fails, the old program stays. The new version removes the old file.

The zip must keep its shape: one folder with the name of the zip, and `NorthstarClient.exe` in it.

**The key.** The secret half is in Windows Credential Manager on the project's computer, never in this repository, at GitHub or on the website. Whoever has it can offer updates to every player. If it is lost, launchers that are already out there can't be told about new versions any more, so keep a copy somewhere else:

```powershell
.\tools\update-key.ps1 -Backup <file outside this folder>   # asks for a password
.\tools\update-key.ps1 -Restore <file>                      # on a new computer
```

**A new version:**

1. Raise `version` in the root `Cargo.toml`, run `tools\companion.ps1` (the in-game mod carries the same number, and a test checks it), and write what is new into the list "New in" in `website\index.html`. The launcher shows the same list.
2. Run the tests, then `tools\package.ps1`. It stops if the program contains the name of a folder on your computer.
3. Publish the zip as a GitHub release.
4. Run `tools\site.ps1 -DownloadUrl <address of the zip at GitHub>`. It compares the hosted file with yours and writes the signed `website\release.json`.
5. Deploy the website. From then on, launchers see the new version.

## Discord status

The launcher offers it only when `APP_ID` in `core\src\discord.rs` holds the Application ID of an application named NorthstarClient at <https://discord.com/developers/applications>. The ID is public. The bot token and the client secret are not needed, and must never be put into this repository. In the release that switches it on, add a line about it to the tables in `README.md` and `website\privacy.html`, and check it once with the real Discord app.

## Website

The player badge needs a list: a Firebase Realtime Database whose rules are in `badges.rules.json`. Its address is `ADDRESS` in `core\src\badges.rs`. While that is `None`, the game shows only the player's own badge, to themselves, and nothing is sent or looked up. Put changed rules online with `.\tools\firebase.cmd deploy --only database --project northstar-launcher`. The free plan has 1 GB of space and 10 GB of downloads a month; beyond that the badges stop, and nothing is charged. The rules let nobody page through the list, but they can't check who writes: someone could remove another player's entry until it is written again (at most 5 minutes). Nobody can give a badge to others, because every game checks the proof.

`website\` is a finished folder of static files. It needs no build step, loads nothing from other servers and has no analytics. It is online at https://northstarclient.web.app, on Firebase Hosting (project ID `northstar-launcher`, free plan), with the settings in `firebase.json`. The first address, https://northstar-launcher.web.app, sends visitors there (`website-moved\`). Any other static web host works too, but then change the host named in `website\privacy.html`.

### Put it online

This needs a Firebase project and Google's upload program. Save [this file](https://firebase.tools/bin/win/instant/latest) (316 MB) as `target\firebase\firebase.exe`, then sign in once with `.\tools\firebase.cmd login`. `.\tools\firebase.cmd logout` signs out again.

1. Try it first: `.\tools\firebase.cmd hosting:channel:deploy preview --only northstarclient --project <project ID>` gives a temporary address that ends after 7 days. Anyone who knows the address can open it.
2. Publish: `.\tools\firebase.cmd deploy --only hosting --project <project ID>`

The free plan limits the traffic, and the film is about 5 MB per new visitor. An earlier version can be put back in the Firebase console under Hosting.

### Switch the download button on

The page says "Windows build coming soon" until there is a signed file to download.

1. Sign and pack the program (see above), then publish `dist\NorthstarClient-<version>-windows-x64.zip` as a release at GitHub. Its address is `https://github.com/Luxisheresob/NorthstarClient/releases/download/v<version>/NorthstarClient-<version>-windows-x64.zip`. **Do this only after Mojang has approved the app registration and a real sign-in and game start worked.**
2. Run `.\tools\site.ps1 -DownloadUrl https://…/NorthstarClient-<version>-windows-x64.zip`
3. Upload `website\` again.

For a release without a signature, add `-Unsigned`. The page then warns about it. The script downloads the hosted file once. The button appears only if `NorthstarClient.exe` has a valid signature and the hosted file is the one in `dist\`. It also writes the version, date, size and checksum.

### Write about a new version

Run `tools\package.ps1`, then `tools\site.ps1` (with `-DownloadUrl` if the button is on). Edit the list under "New in …" in `website\index.html` by hand.

### New pictures and film

- Launcher pictures: run the interface tests, then `cargo run -p northstar --example site_images`.
- `img\ingame.webp` is a real picture from Minecraft 26.3 (1280 × 720). Replace it by hand.
- Showcase: [tools/film/README.md](../tools/film/README.md)
Versions have the form `1.2.3`.
