<img src="web/public/wing.png" width="96" align="right" alt="ChickenWing logo">

# ChickenWing Server 🍗

Shared SSH host lists for a team, with a web UI. The [ChickenWing](https://github.com/spikey46/chickenwing) desktop app
connects to it; the app also keeps working on its own, without any server.

**The server never stores SSH passwords or private keys.** It says where to connect; how you authenticate stays on your
own computer (your ssh config, agent, keys, or a saved login in your system keyring).

## Features

- Groups and subgroups with inherited defaults (user, port, jump host), hosts with tags and notes
- **Permissions** table: what each person or team may see, add and edit, per group (with everything inside it) or per host
- Shared **snippets** (per group) and **port forwardings** (per host), offered in the app to everyone who sees the group or host
- Download the hosts as an ssh config, for use with plain `ssh`
- Invitations by one-time link (no mail server needed), administrators, disable / delete users
- Two-factor sign-in (TOTP) with recovery codes, list and sign out your devices
- Audit log, rate-limited sign-in
- Import of the desktop app's JSON backup

## Run

```sh
git clone https://github.com/spikey46/chickenwing-server && cd chickenwing-server
CW_DOMAIN=ssh.example.org CW_ADMIN_EMAIL=you@example.org docker compose up -d
docker compose logs chickenwing   # open the printed link to create the administrator
```

Already have a reverse proxy? See [Behind your own reverse proxy](#behind-your-own-reverse-proxy).

| Variable | Default | |
|---|---|---|
| `CW_PUBLIC_URL` | `http://<listen>` | address people use; goes into invitation links |
| `CW_ADMIN_EMAIL` | `admin@localhost` | e-mail of the first administrator |
| `CW_TRUST_PROXY` | `0` | `1` = take the client address from `X-Forwarded-For` (only behind your own proxy) |
| `CW_INSECURE_COOKIE` | `0` | `1` = allow the session cookie over plain http (testing only) |
| `CW_LISTEN`, `CW_DB`, `CW_WEB` | | listen address, SQLite file, web files |

Back up: copy the `/data` volume (SQLite), with the server stopped or using `sqlite3 .backup`.

## Behind your own reverse proxy

Run only the server and let your proxy handle TLS:

```sh
CW_DOMAIN=ssh.example.org CW_ADMIN_EMAIL=you@example.org docker compose -f compose.proxy.yaml up -d
docker compose -f compose.proxy.yaml logs chickenwing   # the link that creates the administrator
```

Port 8080 listens on `127.0.0.1`. If the proxy is on another machine, add `CW_BIND=10.0.0.5` (this machine's internal
address) and let only the proxy reach that port. Note that ports published by Docker skip firewalld and ufw rules, so
filter them on the network or in the `DOCKER-USER` chain.

What the proxy has to do:

- serve the server at the root of its own name (`https://ssh.example.org/`), not under a path such as `/chickenwing/`
- use HTTPS: the session cookie is not sent over plain http, and the desktop app refuses it
- set `X-Forwarded-For`, so the sign-in rate limit and audit log see the real client address. The server takes the last
  entry, which is the one your proxy adds. Without a proxy in front, leave `CW_TRUST_PROXY` off.

### nginx

```nginx
server {
    listen 443 ssl;
    server_name ssh.example.org;
    ssl_certificate     /etc/letsencrypt/live/ssh.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/ssh.example.org/privkey.pem;

    client_max_body_size 4m;                      # backup import
    add_header Strict-Transport-Security "max-age=31536000" always;

    location / {
        proxy_pass http://127.0.0.1:8080;         # or the server's internal address
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto https;
    }
}
```

On SELinux systems (Alma, Rocky, Fedora) allow nginx to connect: `setsebool -P httpd_can_network_connect 1`.

### Apache

Needs `mod_ssl`, `mod_proxy`, `mod_proxy_http` and `mod_headers`; `X-Forwarded-For` is added by `mod_proxy` itself.

```apache
<VirtualHost *:443>
    ServerName ssh.example.org
    SSLEngine on
    SSLCertificateFile    /etc/letsencrypt/live/ssh.example.org/fullchain.pem
    SSLCertificateKeyFile /etc/letsencrypt/live/ssh.example.org/privkey.pem

    Header always set Strict-Transport-Security "max-age=31536000"
    ProxyPreserveHost On
    ProxyPass        / http://127.0.0.1:8080/
    ProxyPassReverse / http://127.0.0.1:8080/
</VirtualHost>
```

### Caddy

```
ssh.example.org {
    reverse_proxy 127.0.0.1:8080
}
```

### A certificate from your own CA

The desktop app trusts what the operating system trusts, so add your CA to the system store on each computer.

## Security notes

- Shared hosts cannot carry extra ssh arguments, and addresses, users and jump hosts are restricted to plain
  characters: otherwise whoever can edit a host could run commands on every member's computer (`-o ProxyCommand=…`).
  The app checks the same again, so a compromised server cannot do that either.
- Shared snippets are one line and the app only types them; the member presses Enter. Shared port forwardings listen on
  the member's own computer only (127.0.0.1); remote ones (`-R`) cannot be shared.
- Passwords are hashed with argon2id; only hashes of session and invitation tokens are stored.
- Serve it over HTTPS only.

Found a security problem? Please report it privately through GitHub's "Report a vulnerability".

## Develop

```sh
cargo test && cargo build && python3 tests/e2e.py
(cd web && npm ci && npm run build)    # or: npm run dev, with the server on :8080
CW_INSECURE_COOKIE=1 cargo run
```

## Made with AI

Yes: written with AI, steered by a human. Because we flocking can. 🐔 Please do review it before you trust it with
anything important.

## Licence

AGPL-3.0-or-later. See [LICENSE](LICENSE).
