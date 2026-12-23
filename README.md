<img src="web/public/wing.png" width="96" align="right" alt="ChickenWing logo">

# ChickenWing Server 🍗

Shared SSH host lists for a team, with a web UI. The [ChickenWing](https://github.com/spikey46/chickenwing) desktop app
connects to it; the app also keeps working on its own, without any server.

**The server never stores SSH passwords or private keys.** It says where to connect; how you authenticate stays on your
own computer (your ssh config, agent, keys, or a saved login in your system keyring).

## Features

- Groups and subgroups with inherited defaults (user, port, jump host), hosts with tags and notes
- Teams: each team sees the groups it is given, view or edit, including everything inside them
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

Already have a reverse proxy? Run only the `chickenwing` service, publish port 8080 to the proxy and terminate TLS there.

| Variable | Default | |
|---|---|---|
| `CW_PUBLIC_URL` | `http://<listen>` | address people use; goes into invitation links |
| `CW_ADMIN_EMAIL` | `admin@localhost` | e-mail of the first administrator |
| `CW_TRUST_PROXY` | `0` | `1` = take the client address from `X-Forwarded-For` (only behind your own proxy) |
| `CW_INSECURE_COOKIE` | `0` | `1` = allow the session cookie over plain http (testing only) |
| `CW_LISTEN`, `CW_DB`, `CW_WEB` | | listen address, SQLite file, web files |

Back up: copy the `/data` volume (SQLite), with the server stopped or using `sqlite3 .backup`.

## Security notes

- Shared hosts cannot carry extra ssh arguments, and addresses, users and jump hosts are restricted to plain
  characters: otherwise whoever can edit a host could run commands on every member's computer (`-o ProxyCommand=…`).
  The app checks the same again, so a compromised server cannot do that either.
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
