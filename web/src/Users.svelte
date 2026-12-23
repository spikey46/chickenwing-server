<script>
  import { api, when } from "./lib.js";
  let { me, say } = $props();

  let users = $state([]), invites = $state([]);
  let email = $state(""), admin = $state(false), link = $state("");

  async function load() {
    [users, invites] = await Promise.all([api("GET", "/users"), api("GET", "/invites")]);
  }
  $effect(() => { load().catch((e) => say(e.message)); });

  const run = (p) => p.then(load).catch((e) => say(e.message));
  async function invite(e) {
    e.preventDefault();
    try {
      link = (await api("POST", "/invites", { email, is_admin: admin })).link;
      email = ""; admin = false;
      await load();
    } catch (err) { say(err.message); }
  }
</script>

<h1>Users</h1>
<p class="muted">A new user sees nothing until something is shared with them: open <a href="#/">Hosts</a>, select a group and press <b>Share…</b>.</p>
<div class="card">
  <h2>Invite</h2>
  <form class="row" onsubmit={invite}>
    <input class="grow" style="width:auto" type="email" bind:value={email} placeholder="colleague@example.org" required />
    <label class="check"><input type="checkbox" bind:checked={admin} /> administrator</label>
    <button class="primary">Create invitation</button>
  </form>
  {#if link}
    <p class="muted">Send this link yourself; it works once, for 7 days, and is not shown again:</p>
    <div class="row"><span class="mono grow">{link}</span><button onclick={() => navigator.clipboard.writeText(link).then(() => say("Copied"), () => say("Copy it by hand"))}>Copy</button></div>
  {/if}
  {#each invites as i (i.id)}
    <div class="row"><span class="grow">{i.email}{i.is_admin ? " (admin)" : ""} <span class="muted">invited, until {when(i.expires)}</span></span>
      <button class="danger" onclick={() => run(api("DELETE", `/invites/${i.id}`))}>Withdraw</button></div>
  {/each}
</div>

<div class="table-wrap">
  <table>
    <thead><tr><th>User</th><th>2FA</th><th>Last seen</th><th></th></tr></thead>
    <tbody>
      {#each users as u (u.id)}
        <tr>
          <td><b>{u.name}</b> <span class="muted">{u.email}{u.is_admin ? " · admin" : ""}{u.disabled ? " · disabled" : ""}</span></td>
          <td>{u.totp ? "on" : "off"}</td>
          <td class="muted">{when(u.last_seen)}</td>
          <td>
            <div class="row">
              {#if u.id !== me.id}
                <button onclick={() => run(api("PUT", `/users/${u.id}`, { is_admin: !u.is_admin }))}>{u.is_admin ? "Remove admin" : "Make admin"}</button>
                <button onclick={() => run(api("PUT", `/users/${u.id}`, { disabled: !u.disabled }))}>{u.disabled ? "Enable" : "Disable"}</button>
                {#if u.totp}<button onclick={() => confirm(`Turn off 2FA for ${u.email}?`) && run(api("PUT", `/users/${u.id}`, { reset_2fa: true }))}>Reset 2FA</button>{/if}
                <button class="danger" onclick={() => confirm(`Delete ${u.email}?`) && run(api("DELETE", `/users/${u.id}`))}>Delete</button>
              {/if}
            </div>
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
