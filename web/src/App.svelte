<script>
  import { api } from "./lib.js";
  import SignIn from "./SignIn.svelte";
  import Hosts from "./Hosts.svelte";
  import Users from "./Users.svelte";
  import Teams from "./Teams.svelte";
  import Access from "./Access.svelte";
  import Audit from "./Audit.svelte";
  import Account from "./Account.svelte";

  let me = $state(null), loaded = $state(false), hash = $state(location.hash), message = $state("");
  const route = $derived(hash.replace(/^#\/?/, "").split("/"));

  const load = () => api("GET", "/me").then((u) => (me = u), () => (me = null)).finally(() => (loaded = true));
  load();

  let timer;
  function say(m) {
    message = m;
    clearTimeout(timer);
    timer = setTimeout(() => (message = ""), 8000);
  }
  async function signOut() {
    await api("POST", "/logout", {}).catch(() => {});
    me = null;
    location.hash = "";
  }
  const pages = $derived([["", "Hosts"], ...(me?.is_admin ? [["users", "Users"], ["teams", "Teams"], ["access", "Permissions"], ["audit", "Audit log"]] : []), ["account", "Account"]]);
</script>

<svelte:window onhashchange={() => (hash = location.hash)} />

{#if route[0] === "invite"}
  <SignIn invite={route[1]} onsignedin={load} />
{:else if !loaded}
  <div class="center muted">Loading…</div>
{:else if !me}
  <SignIn onsignedin={load} />
{:else}
  <header>
    <span class="brand"><img src="/wing.png" width="26" height="26" alt="" />ChickenWing</span>
    {#each pages as [id, name]}
      <button class={{ on: (route[0] || "") === id }} onclick={() => (location.hash = `/${id}`)}>{name}</button>
    {/each}
    <span class="grow"></span>
    <button onclick={signOut}>Sign out</button>
  </header>
  <main>
    {#if route[0] === "users" && me.is_admin}<Users {me} {say} />
    {:else if route[0] === "teams" && me.is_admin}<Teams {say} />
    {:else if route[0] === "access" && me.is_admin}<Access {say} focus={route[1]} />
    {:else if route[0] === "audit" && me.is_admin}<Audit {say} />
    {:else if route[0] === "account"}<Account {me} {say} onchange={load} />
    {:else}<Hosts {me} {say} />{/if}
  </main>
{/if}

{#if message}
  <div role="status" style="position:fixed;bottom:16px;left:50%;transform:translateX(-50%);white-space:pre-line;z-index:10" class="card">{message}</div>
{/if}
