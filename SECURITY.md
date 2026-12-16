# Security

Please report a security hole privately to **northstarclient@outlook.com**, not in a public issue. Say what you did, what happened, and which version you used. Never send passwords, sign-in codes or tokens. You can write about it publicly once a fix is out.

Only the newest version gets fixes.

## What protects players

- The Microsoft sign-in happens on Microsoft's website. The launcher never sees the password. The long-lived sign-in is in Windows Credential Manager.
- The list of account names and the key of the in-game mod screen are encrypted by Windows for the signed-in user.
- Every connection uses HTTPS, and each service may contact only a fixed list of hosts. Downloads are compared with the provider's checksums.
- Mods, packs and backups are treated as untrusted: paths, sizes and compression are checked before anything is unpacked.

## What it can't do

- Programs that run as the same Windows user, or as administrator, can read what that user can read.
- Worlds, mods, settings and logs are ordinary files, because Minecraft and the player need to open them.
- A mod is a program. NorthstarClient looks for known cheat clients and dangerous archives, but it can't prove that a mod is harmless.