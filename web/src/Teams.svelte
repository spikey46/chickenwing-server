<script>
  import { api, tree } from "./lib.js";
  import Modal from "./Modal.svelte";
  let { say } = $props();

  let teams = $state([]), users = $state([]), groups = $state([]);
  let form = $state(null), error = $state("");
  const list = $derived(tree(groups));

  async function load() {
    const [t, u, s] = await Promise.all([api("GET", "/teams"), api("GET", "/users"), api("GET", "/sync")]);
    teams = t; users = u; groups = s.groups;
  }
  $effect(() => { load().catch((e) => say(e.message)); });

  function edit(t) {
    error = "";
    form = { id: t?.id, name: t?.name ?? "", members: [...(t?.members ?? [])],
             access: Object.fromEntries((t?.grants ?? []).map((g) => [g.group_id, g.can_edit ? "edit" : "view"])) };
  }
  async function save(e) {
    e.preventDefault();
    const grants = Object.entries(form.access).filter(([, v]) => v).map(([id, v]) => ({ group_id: Number(id), can_edit: v === "edit" }));
    try {
      await api(form.id ? "PUT" : "POST", form.id ? `/teams/${form.id}` : "/teams", { name: form.name, members: form.members, grants });
      form = null;
      await load();
    } catch (err) { error = err.message; }
  }
  async function remove() {
    if (!confirm(`Delete team ${form.name}?`)) return;
    try { await api("DELETE", `/teams/${form.id}`); form = null; await load(); } catch (err) { error = err.message; }
  }
  const path = (id) => list.find((g) => g.id === id)?.path ?? "?";
</script>

<div class="row"><h1 class="grow">Teams</h1><button class="primary" onclick={() => edit(null)}>＋ New team</button></div>
<p class="muted">Optional, for when several people need the same access. To share a group with one person, open <a href="#/">Hosts</a>, select the group and press <b>Share…</b>.
  A team sees the groups it is given, with everything inside them; “edit” also allows changing hosts and subgroups there.</p>
{#each teams as t (t.id)}
  <div class="card">
    <div class="row"><h2 class="grow">{t.name}</h2><button onclick={() => edit(t)}>Edit</button></div>
    <div class="muted">{t.members.map((id) => users.find((u) => u.id === id)?.email).join(", ") || "No members"}</div>
    <div>{t.grants.map((g) => `${path(g.group_id)} (${g.can_edit ? "edit" : "view"})`).join(" · ") || "No groups"}</div>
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
      <h2>Groups</h2>
      {#each list as g (g.id)}
        <div class="row" style:padding-left="{g.depth * 16}px">
          <span class="grow">{g.name}</span>
          <select style="width:auto" aria-label="Access to {g.path}" bind:value={() => form.access[g.id] ?? "", (v) => (form.access[g.id] = v)}>
            <option value="">no access</option><option value="view">view</option><option value="edit">edit</option>
          </select>
        </div>
      {:else}
        <p class="muted">No groups yet.</p>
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
