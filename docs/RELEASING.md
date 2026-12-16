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

## Publish launcher updates

Update checks are switched off in this build. To switch them on, the project needs a server it controls and a signing key.

1. Create an Ed25519 key pair on an offline computer. Keep the private key out of this repository and off the web server.
2. In `core/src/updates.rs`, set `RELEASE_HOSTS` (host names), `ENDPOINT` (the HTTPS address of the release file) and `PUBLIC_KEY` (Base64 of the 32-byte public key).
3. Raise `version` in the root `Cargo.toml`, then run `tools\package.ps1`.
4. Publish the zip and a release file in this format:

```json
{"payload": "{\"version\":\"0.3.0\",\"notes\":\"…\",\"file_name\":\"NorthstarClient-0.3.0-windows-x64.zip\",\"url\":\"https://…\",\"size\":123,\"sha256\":\"…\"}", "signature": "<Base64 Ed25519 signature of the payload text>"}
```

The launcher rejects a release file without a valid signature, a download from any other host, and a file with the wrong size or checksum. It shows the release notes and lets the player decline. It downloads the zip and opens its folder, but never runs it.

## Website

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

The script downloads the hosted file once. The button appears only if `NorthstarClient.exe` has a valid signature and the hosted file is the one in `dist\`. It also writes the version, date, size and checksum.

### Write about a new version

Run `tools\package.ps1`, then `tools\site.ps1` (with `-DownloadUrl` if the button is on). Edit the list under "New in …" in `website\index.html` by hand.

### New pictures and film

- Launcher pictures: run the interface tests, then `cargo run -p northstar --example site_images`.
- `img\ingame.webp` is a real picture from Minecraft 26.3 (1280 × 720). Replace it by hand.
- Showcase: [tools/film/README.md](../tools/film/README.md)
Versions have the form `1.2.3`.
