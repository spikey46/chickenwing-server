<script>
  import { api, when } from "./lib.js";
  let { me, say, onchange } = $props();

  let sessions = $state([]);
  let password = $state(""), fresh = $state("");
  let setup = $state(null), code = $state(""), recovery = $state(null), offPassword = $state("");

  const load = () => api("GET", "/me/sessions").then((s) => (sessions = s)).catch((e) => say(e.message));
  $effect(() => { load(); });

  async function run(e, f) {
    e?.preventDefault();
    try { await f(); } catch (err) { say(err.message); }
  }
  const changePassword = (e) => run(e, async () => {
    await api("POST", "/me/password", { password, new: fresh });
    password = fresh = "";
    say("Password changed, other sessions were signed out");
    await load();
  });
  const start = () => run(null, async () => (setup = await api("POST", "/me/totp/start", {})));
  const enable = (e) => run(e, async () => {
    recovery = (await api("POST", "/me/totp/enable", { code })).recovery;
    setup = null; code = "";
    onchange();
  });
  const disable = (e) => run(e, async () => {
    await api("POST", "/me/totp/disable", { password: offPassword });
    offPassword = ""; recovery = null;
    onchange();
  });
</script>

<h1>{me.name} <span class="muted">{me.email}</span></h1>

<div class="card">
  <h2>Two-factor sign-in</h2>
  {#if recovery}
    <p>2FA is on. Save these recovery codes now; each works once and they are not shown again:</p>
    <pre class="mono">{recovery.join("\n")}</pre>
  {/if}
  {#if me.totp}
    <form class="row" onsubmit={disable}>
      <input style="width:auto" type="password" bind:value={offPassword} placeholder="Password" required />
      <button class="danger">Turn 2FA off</button>
    </form>
  {:else if setup}
    <p class="muted">Scan with an authenticator app, then enter the code it shows.</p>
    <img src="data:image/png;base64,{setup.qr}" alt="QR code for the authenticator app" width="200" height="200" />
    <p class="mono">{setup.secret}</p>
    <form class="row" onsubmit={enable}>
      <input style="width:auto" bind:value={code} inputmode="numeric" autocomplete="one-time-code" placeholder="123456" required />
      <button class="primary">Turn on</button>
    </form>
  {:else}
    <div><button class="primary" onclick={start}>Set up 2FA</button></div>
  {/if}
</div>

<div class="card">
  <h2>Password</h2>
  <form onsubmit={changePassword}>
    <label>Current password <input type="password" bind:value={password} required autocomplete="current-password" /></label>
    <label>New password (at least 12 characters) <input type="password" bind:value={fresh} required minlength="12" autocomplete="new-password" /></label>
    <div><button>Change password</button></div>
  </form>
</div>

<div class="card">
  <h2>Signed-in devices</h2>
  {#each sessions as s (s.id)}
    <div class="row">
      <span class="grow">{s.kind === "app" ? "App" : "Browser"} <span class="muted">{s.label} · last seen {when(s.last_seen)}{s.current ? " · this one" : ""}</span></span>
      {#if !s.current}<button class="danger" onclick={() => run(null, async () => { await api("DELETE", `/me/sessions/${s.id}`); await load(); })}>Sign out</button>{/if}
    </div>
  {/each}
</div>
