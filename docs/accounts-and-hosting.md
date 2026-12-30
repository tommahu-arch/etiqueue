# Accounts and hosting

## State

Local accounts are built (the user chose them first, 2026-12-30), following this file. Google sign-in is not built. The move to the Tiny is not done, and nothing has been tested behind a real proxy.

## Installing on a server

The files are in `contrib/`. Run these as root, from the project folder, after a release build.

1. Install `ptouch-print` and `fontconfig`.
2. `install -m755 target/release/etiqueue /usr/local/bin/`
3. `install -m644 contrib/etiqueue.sysusers /etc/sysusers.d/etiqueue.conf && systemd-sysusers`
4. `install -m644 contrib/70-etiqueue.rules /etc/udev/rules.d/ && udevadm control --reload`, then reconnect the printer.
5. Copy `contrib/etiqueue.env.example` to `/etc/etiqueue.env` and fill it in.
6. `install -m644 contrib/etiqueue.service /etc/systemd/system/ && systemctl daemon-reload && systemctl enable --now etiqueue`
7. Set up the proxy from `contrib/nginx.conf.example` and a certificate.
8. `journalctl -u etiqueue` shows the setup code for the first account.

To move existing labels, stop both programs and copy `etiqueue.db` from the workstation's data folder to `/var/lib/etiqueue/`, owned by `etiqueue`.

A locked-out user: `sudo -u etiqueue env ETIQUEUE_DATA=/var/lib/etiqueue ETIQUEUE_PUBLIC_URL=https://etiqueue.example.org etiqueue reset-password NAME` prints a link to choose a new password.

## Network access

- Listen on `127.0.0.1` by default. Require sign-in before listening on the network: otherwise anyone who can reach the app can print.
- Even on localhost, check the `Host` and `Origin` headers. Otherwise any website open in the browser could trigger a print or change the queue.

## Sign-in

Required by the user: local accounts with enrollment as an alternative to Google, robust password hashing, and any domain or dynamic DNS provider. The details below are proposed.

- The installer enables **local accounts, Google or both**. The rest of the app only sees "who is this person", whichever is used.
- **No sign-in** is only for a single user on the workstation. Make it an explicit setting that also refuses to listen on the network or behind a proxy. Never infer it from a request coming from localhost: behind a reverse proxy, every request does.
- **First account:** becomes the administrator. Creating it needs a one-time setup code shown in the server's terminal or log, so a stranger on the network can't claim it.
- **Enrollment:** the administrator creates a one-time invitation link that expires. Store only its hash. No open sign-up. The invited person chooses a local password or, if enabled, Google.
- **Administrator:** invites and removes users and resets passwords. Removing a user or resetting a password ends that user's sessions. Everyone has the same rights for labels, templates and printing.
- **Sessions:** a random token in a `Secure`, `HttpOnly`, `SameSite` cookie, stored hashed on the server so it can be revoked. Protect every change against cross-site requests.

**Passwords**
- Argon2id through a maintained crate, with a unique random salt per password. No home-made cryptography.
- Take the parameters from current OWASP guidance ([OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html)): at least 19 MiB of memory, 2 iterations and 1 degree of parallelism when this was written. Raise them if the Tiny allows. Rehash at the next sign-in when they change.
- Limit failed sign-ins per account and per address, with the same error whether or not the account exists. Hashing must not block other requests.

**Google** (OpenID Connect)
- Use a maintained library. Identify people by Google's stable subject ID (`sub`), not by email address, which can change.
- Link a Google identity to an account only through an invitation, or while the person is signed in to that account. Never link automatically because the email addresses match.
- Signing in needs an internet connection.

## Address and HTTPS

- **The public URL is a setting.** Nothing in the code depends on a domain or DNS provider. Provider examples belong in the documentation only.
- HTTPS comes from the reverse proxy, with an automatic certificate (ACME) or the installer's own. Trust forwarded headers only from proxy addresses set in the configuration.
- Local accounts work without a domain, but use HTTPS as well: without it, passwords cross the network unencrypted.
- Google requires HTTPS and a host under a public domain suffix for the redirect address, and refuses raw IP addresses. Localhost is exempt, which helps development ([Google](https://developers.google.com/identity/protocols/oauth2/web-server)).
- Do not expose the app to the internet. For access from outside, use a VPN.
- Configuration holds the public URL, Google client ID and secret, and DNS tokens. Commit only an example file with placeholders.

**The user's own setup, as a documentation example (DuckDNS)**
- Address: `etiqueue.<name>.duckdns.org`, below an existing DuckDNS name.
- DuckDNS can't give this name an address of its own: it should resolve to the same address as `<name>.duckdns.org`. So a **local DNS entry on the router** must point `etiqueue.<name>.duckdns.org` to the Tiny. **To check on the user's network.**
- Devices that skip the router's DNS (mobile data, "private DNS", some browsers and VPNs) won't get the local address and can't reach the app.
- `duckdns.org` is on the public suffix list ([list](https://github.com/publicsuffix/list)), so it should meet Google's rule. **Not tested: try the redirect address in Google's console before building on it.**
- Certificate: Let's Encrypt with a DNS-01 challenge, for example acme.sh with its `dns_duckdns` module ([module](https://github.com/acmesh-official/acme.sh/blob/master/dnsapi/dns_duckdns.sh)). This needs no open port. DuckDNS serves one TXT record for a name and everything below it ([DuckDNS API](https://www.duckdns.org/spec.jsp)), so don't renew two certificates for the same DuckDNS name at the same time. The full name appears in public certificate logs.
