# Email access approval

Optional. A person confirms an email address with a one-time code, an administrator approves or rejects the request, and the person gets an email with the outcome.

It is separate from the Microsoft sign-in. An approval gives nobody a Minecraft account and skips no ownership check. At the moment nothing in the launcher is locked behind an approval: it only shows the status.

**Nothing is running yet.** This repository contains the service, but no mailbox, no provider account and no server. You have to create those yourself, outside the launcher.

## What you need

1. **A mailbox or sender address** at a domain you control, for example `northstar@your-domain`. Create it with your mail provider.
2. **An SMTP account** for sending. Either the mailbox's own, or that of a transactional email provider. Set up the SPF and DKIM records it asks for, or messages end up in spam.
3. **A server** with a domain name and HTTPS. The service speaks plain HTTP on 127.0.0.1 and belongs behind a reverse proxy such as Caddy or nginx.

## Try it without email

```powershell
. .\env.ps1
$env:NORTHSTAR_ACCESS_DEV = '1'
$env:NORTHSTAR_ACCESS_DATA = 'target\access-preview'
cargo run -p northstar-access
```

Open <http://127.0.0.1:8787/admin>. In this mode nothing is sent. Every message becomes a text file in `target\access-preview\outbox`, and the pages say so. Development mode refuses to run on a public address, because those files contain codes.

## Settings

All settings are environment variables. Never write the password into a file of this repository.

| Variable | Meaning |
|---|---|
| `NORTHSTAR_ACCESS_PUBLIC_URL` | Address people use, `https://access.your-domain` |
| `NORTHSTAR_ACCESS_FROM` | Sender address |
| `NORTHSTAR_ACCESS_ADMIN` | Administrator address. It receives the approval links and the sign-in codes for the admin page |
| `NORTHSTAR_ACCESS_SMTP_HOST`, `_SMTP_USER` | From your mail provider |
| `NORTHSTAR_ACCESS_SMTP_PASSWORD` or `_SMTP_PASSWORD_FILE` | The password, or the path of a file from your secret store that contains it |
| `NORTHSTAR_ACCESS_SMTP_TLS`, `_SMTP_PORT` | `starttls` (default, port 587) or `tls` (port 465). Unencrypted sending is not possible |
| `NORTHSTAR_ACCESS_BIND` | Default `127.0.0.1:8787` |
| `NORTHSTAR_ACCESS_DATA` | Data folder, default `access-data`. Only the service's own user should be able to read it |
| `NORTHSTAR_ACCESS_TRUST_PROXY` | `1` behind your own reverse proxy, so that limits count visitors and not the proxy. The proxy must set `X-Forwarded-For`. Leave it out otherwise |

If something is missing, the service starts, names the missing variables, and answers every request with "Email delivery is not set up".

## Connect the launcher

The address is fixed when the launcher is built, so that no setting or file can send people to another server:

```powershell
$env:NORTHSTAR_ACCESS_URL = 'https://access.your-domain'
.\tools\package.ps1
```

Without it, Settings > Accounts says that the feature is not available in this build.

## How it protects people

- Codes work for 15 minutes, approval links for 3 days, the admin sign-in for 8 hours. Codes and links work once.
- Opening an approval link changes nothing. The administrator has to press Approve or Reject, so mail scanners that follow links can't decide.
- Five wrong attempts end a code. One address gets at most one message per 50 seconds, 3 in 15 minutes and 10 a day. One visitor can ask 10 times an hour.
- The answer to a request is the same for new, known, approved and rejected addresses.
- `access.json` holds the address, the status, two dates and whether the outcome was sent. Codes, links and sign-ins are stored only as SHA-256 hashes. Rejected addresses are deleted after 90 days, others when the person deletes them in the launcher.
- `audit.log` records changes of status with a request number. It contains no address, token or message.

The limits are kept in memory and start again when the service restarts. Back up `access.json`, and treat it as personal data. If you offer this to the public, data protection law such as the GDPR applies to you as the operator.
