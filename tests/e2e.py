#!/usr/bin/env python3
"""End to end: starts the built server on a temporary database and drives the API.
    cargo build && python3 tests/e2e.py
"""
import base64, hmac, json, os, struct, subprocess, sys, tempfile, time, urllib.request, urllib.error

PORT = int(os.environ.get("E2E_PORT", "8765"))
BASE = f"http://127.0.0.1:{PORT}"
PW = "correct-horse-battery-1"


def req(method, path, body=None, token=None, headers=None):
    h = {"Content-Type": "application/json", **(headers or {})}
    if token:
        h["Authorization"] = f"Bearer {token}"
    r = urllib.request.Request(BASE + path, data=None if body is None else json.dumps(body).encode(), headers=h, method=method)
    try:
        with urllib.request.urlopen(r) as res:
            raw = res.read()
            is_json = "json" in res.headers.get("Content-Type", "")
            return res.status, json.loads(raw) if is_json else raw.decode(), res.headers
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            return e.code, json.loads(raw), e.headers
        except ValueError:
            return e.code, raw.decode(), e.headers


def totp(secret, step=None):
    key = base64.b32decode(secret + "=" * (-len(secret) % 8))
    d = hmac.new(key, struct.pack(">Q", step if step is not None else int(time.time()) // 30), "sha1").digest()
    o = d[-1] & 15
    return f"{(struct.unpack('>I', d[o:o + 4])[0] & 0x7fffffff) % 1000000:06d}"


checks = 0


def ok(cond, what):
    global checks
    checks += 1
    if not cond:
        sys.exit(f"FAILED: {what}")


def login(email, password=PW, code=""):
    return req("POST", "/api/login", {"email": email, "password": password, "code": code, "client": "app"})


def accept(link, name):
    token = link.rsplit("/", 1)[1]
    s, b, _ = req("POST", "/api/invite/accept", {"token": token, "name": name, "password": PW})
    ok(s == 200, f"accept {name}: {b}")
    s, b, _ = req("POST", "/api/invite/accept", {"token": token, "name": name, "password": PW})
    ok(s == 400, "an invitation works once")


def main():
    tmp = tempfile.mkdtemp()
    env = dict(os.environ, CW_DB=f"{tmp}/t.db", CW_LISTEN=f"127.0.0.1:{PORT}", CW_ADMIN_EMAIL="boss@example.org", CW_WEB=f"{tmp}")
    open(f"{tmp}/index.html", "w").write("<!doctype html>ui")
    exe = os.path.join(os.path.dirname(__file__), "..", "target", "debug", "chickenwing-server")
    p = subprocess.Popen([exe], env=env, stdout=subprocess.PIPE, text=True)
    try:
        link = ""
        for line in p.stdout:
            if "/#/invite/" in line:
                link = line.strip()
            if line.startswith("ChickenWing Server on"):
                break
        ok(link, "first start prints the administrator invitation")
        accept(link, "Boss")
        s, b, _ = login("boss@example.org")
        ok(s == 200, "admin signs in")
        admin = b["token"]

        s, b, h = req("POST", "/api/login", {"email": "boss@example.org", "password": PW})
        cookie = h.get("Set-Cookie", "")
        ok("HttpOnly" in cookie and "SameSite=Strict" in cookie and "Secure" in cookie and "token" not in b, "web gets a protected cookie, no token")
        ok(req("GET", "/api/me", headers={"Cookie": cookie.split(";")[0]})[0] == 200, "cookie works")
        ok(req("GET", "/api/sync")[0] == 401 and req("GET", "/api/sync", token="x" * 64)[0] == 401, "no access without a session")

        def make(path, body, token=admin):
            s, b, _ = req("POST", path, body, token)
            ok(s == 200, f"POST {path} {body}: {b}")
            return b

        lon = make("/api/groups", {"name": "London", "color": "#f2994a", "user": "ops"})["id"]
        cdn = make("/api/groups", {"name": "CDN", "parent": lon})["id"]
        secret_g = make("/api/groups", {"name": "Finance"})["id"]
        make("/api/hosts", {"group_id": cdn, "address": "cdn-1.example.org"})
        hid = make("/api/hosts", {"group_id": secret_g, "address": "10.0.0.9", "label": "ledger"})["id"]

        for bad in [{"address": "-oProxyCommand=id"}, {"address": "a b"}, {"address": "ok", "jump": "-oProxyCommand=id"},
                    {"address": "ok", "user": "-x"}, {"address": "ok;id"}]:
            ok(req("POST", "/api/hosts", {"group_id": cdn, **bad}, admin)[0] == 400, f"rejected {bad}")

        for email in ["view@example.org", "edit@example.org"]:
            accept(make("/api/invites", {"email": email})["link"], email)
        users = {u["email"]: u["id"] for u in req("GET", "/api/users", token=admin)[1]}
        view = login("view@example.org")[1]["token"]
        edit = login("edit@example.org")[1]["token"]
        ok(req("GET", "/api/sync", token=view)[1] == {"groups": [], "hosts": []}, "a new user sees nothing")
        make("/api/teams", {"name": "viewers", "members": [users["view@example.org"]], "grants": [{"group_id": lon}]})
        make("/api/teams", {"name": "editors", "members": [users["edit@example.org"]], "grants": [{"group_id": cdn, "can_edit": True}]})

        s, b, _ = req("GET", "/api/sync", token=view)
        ok([h["address"] for h in b["hosts"]] == ["cdn-1.example.org"], "a grant covers the subtree only")
        ok({g["name"] for g in b["groups"]} == {"London", "CDN"} and not any(g["can_edit"] for g in b["groups"]), "viewer cannot edit")
        ok(req("POST", "/api/hosts", {"group_id": cdn, "address": "x.example.org"}, view)[0] == 403, "viewer may not add")
        s, b, _ = req("GET", "/api/sync", token=edit)
        ok({g["name"]: g["can_edit"] for g in b["groups"]} == {"London": False, "CDN": True}, "editor of a subgroup sees the parent's name only")
        make("/api/hosts", {"group_id": cdn, "address": "cdn-2.example.org"}, edit)
        ok(req("DELETE", f"/api/hosts/{hid}", token=edit)[0] == 404, "another team's host does not exist for you")
        ok(req("PUT", f"/api/hosts/{hid}", {"group_id": cdn, "address": "10.0.0.9"}, edit)[0] == 404, "nor can it be pulled over")
        ok(req("DELETE", f"/api/groups/{lon}", token=edit)[0] == 404, "editor of CDN may not delete London")
        ok(req("DELETE", f"/api/groups/{cdn}", token=edit)[0] == 404, "nor the group granted to them, which sits under London")
        ok(req("PUT", f"/api/groups/{lon}", {"name": "London", "parent": cdn}, admin)[0] == 400, "no cycles")
        ok(req("POST", "/api/groups", {"name": "Top"}, edit)[0] == 403, "only admins add top-level groups")
        for path in ["/api/users", "/api/teams", "/api/invites", "/api/audit"]:
            ok(req("GET", path, token=edit)[0] == 403, f"{path} is for admins")
        ok(req("POST", "/api/import", {}, edit)[0] == 403, "import is for admins")

        s, b, _ = req("POST", "/api/import", {
            "groups": [{"id": "b", "name": "Sub", "parent": "a"}, {"id": "a", "name": "Office"}],
            "hosts": [{"label": "nas", "address": "nas.lan", "group": "b", "extra_args": ["-oProxyCommand=id"], "identity": "~/k"},
                      {"label": "bad", "address": "-x"}, {"address": "loose.lan"}]}, admin)
        ok(s == 200 and b["hosts"] == 2 and b["groups"] == 2 and len(b["skipped"]) == 2, f"import: {b}")
        s, b, _ = req("GET", "/api/sync", token=admin)
        ok("extra_args" not in json.dumps(b) and "ProxyCommand" not in json.dumps(b), "no extra arguments are ever handed out")

        # sharing a group directly with one person
        make("/api/invites", {"email": "solo@example.org"})
        accept(make("/api/invites", {"email": "solo@example.org"})["link"], "solo@example.org")
        solo = login("solo@example.org")[1]["token"]
        sid = {u["email"]: u["id"] for u in req("GET", "/api/users", token=admin)[1]}["solo@example.org"]
        share = lambda body, token=admin: req("PUT", f"/api/groups/{lon}/access", body, token)[0]
        ok(share({"users": [{"id": sid, "level": "view"}]}, edit) == 403, "only admins share")
        ok(share({"users": [{"id": sid, "level": "view"}]}) == 200, "share with one person")
        s, b, _ = req("GET", "/api/sync", token=solo)
        ok({g["name"] for g in b["groups"]} == {"London", "CDN"} and not any(g["can_edit"] for g in b["groups"]), "view includes subgroups")
        s, b, _ = req("GET", f"/api/groups/{cdn}/access", token=admin)
        mine = next(u for u in b["users"] if u["id"] == sid)
        ok(mine["level"] == "none" and mine["also"] == "view from London", f"inherited access is shown: {mine}")
        ok(next(t for t in b["teams"] if t["name"] == "viewers")["also"] == "view from London", "teams too")
        s, b, _ = req("GET", f"/api/groups/{lon}/access", token=admin)
        ok(next(t for t in b["teams"] if t["name"] == "viewers")["level"] == "view", "sharing with people left the teams alone")
        ok(share({"users": [{"id": sid, "level": "edit"}]}) == 200, "raise to edit")
        ok(req("POST", "/api/hosts", {"group_id": cdn, "address": "solo.example.org"}, solo)[0] == 200, "edit lets them add")
        ok(share({"users": [{"id": sid, "level": "none"}]}) == 200 and req("GET", "/api/sync", token=solo)[1]["hosts"] == [], "and taking it away")

        s, b, _ = req("POST", "/api/me/totp/start", {}, edit)
        secret = b["secret"]
        ok(s == 200 and b["qr"], "2FA setup gives a secret and a QR code")
        step = int(time.time()) // 30
        s, b, _ = req("POST", "/api/me/totp/enable", {"code": totp(secret, step - 1)}, edit)
        ok(s == 200 and len(b["recovery"]) == 8, f"2FA on: {b}")
        codes = b["recovery"]
        s, b, _ = login("edit@example.org")
        ok(s == 401 and b.get("totp_required"), "password alone is not enough now")
        ok(login("edit@example.org", code=totp(secret, step - 1))[0] == 401, "a code cannot be replayed")
        ok(login("edit@example.org", code=totp(secret))[0] == 200, "current code works")
        ok(login("edit@example.org", code=codes[0])[0] == 200 and login("edit@example.org", code=codes[0])[0] == 401, "recovery code works once")

        s, b, _ = req("PUT", f"/api/users/{users['view@example.org']}", {"disabled": True}, admin)
        ok(s == 200 and req("GET", "/api/sync", token=view)[0] == 401 and login("view@example.org")[0] == 401, "disabling ends sessions")
        ok(req("PUT", f"/api/users/{users['boss@example.org']}", {"is_admin": False}, admin)[0] == 400, "the last admin stays")
        for _ in range(10):
            login("boss@example.org", "wrong-password-xx")
        ok(login("boss@example.org")[0] == 429, "guessing is rate limited")

        s, b, h = req("GET", "/anything")
        ok(s == 200 and "default-src 'self'" in h["Content-Security-Policy"], "web UI with security headers")
        print(f"e2e: {checks} checks passed")
    finally:
        p.terminate()


if __name__ == "__main__":
    main()
