<script>
  import { api } from "./lib.js";
  import Modal from "./Modal.svelte";
  let { say } = $props();

  let teams = $state([]), users = $state([]);
  let form = $state(null), error = $state("");

  async function load() {
    [teams, users] = await Promise.all([api("GET", "/teams"), api("GET", "/users")]);
  }
  $effect(() => { load().catch((e) => say(e.message)); });

  function edit(t) {
    error = "";
    form = { id: t?.id, name: t?.name ?? "", members: [...(t?.members ?? [])] };
  }
  async function save(e) {
    e.preventDefault();
    try {
      await api(form.id ? "PUT" : "POST", form.id ? `/teams/${form.id}` : "/teams", { name: form.name, members: form.members });
      form = null;
      await load();
    } catch (err) { error = err.message; }
  }
  async function remove() {
    if (!confirm(`Delete team ${form.name}?`)) return;
    try { await api("DELETE", `/teams/${form.id}`); form = null; await load(); } catch (err) { error = err.message; }
  }
</script>

<div class="row"><h1 class="grow">Teams</h1><button class="primary" onclick={() => edit(null)}>＋ New team</button></div>
<p class="muted">Optional, for when several people need the same. What a team may see, add and edit is set under <a href="#/access">Permissions</a>.</p>
{#each teams as t (t.id)}
  <div class="card">
    <div class="row"><h2 class="grow">{t.name}</h2><button onclick={() => edit(t)}>Edit</button></div>
    <div class="muted">{t.members.map((id) => users.find((u) => u.id === id)?.email).join(", ") || "No members"}</div>
  </div>
{/each}

{#if form}
  <Modal title={form.id ? "Edit team" : "New team"} onclose={() => (form = null)}>
    <form onsubmit={save}>
      <label>Name <input bind:value={form.name} required /></label>
      <h2>Members</h2>
      {#each users as u (u.id)}
        <label class="check"><input type="checkbox" value={u.id} bind:group={form.members} /> {u.name} <span class="muted">{u.email}</span></label>
      {/each}
      {#if error}<p class="error">{error}</p>{/if}
      <div class="row">
        {#if form.id}<button type="button" class="danger" onclick={remove}>Delete</button>{/if}
        <span class="grow"></span>
        <button type="button" onclick={() => (form = null)}>Cancel</button>
        <button class="primary">Save</button>
      </div>
    </form>
  </Modal>
{/if}
