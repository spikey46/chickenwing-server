<!-- Who one group is shared with: every person and team, with the access they get. -->
<script>
  import { api } from "./lib.js";
  import Modal from "./Modal.svelte";
  let { group, onclose, onsaved } = $props();

  let users = $state(null), teams = $state([]), error = $state("");
  $effect(() => { api("GET", `/groups/${group.id}/access`).then((r) => { users = r.users; teams = r.teams; }, (e) => (error = e.message)); });

  async function save(e) {
    e.preventDefault();
    const pick = (l) => l.map(({ id, level }) => ({ id, level }));
    try {
      await api("PUT", `/groups/${group.id}/access`, { users: pick(users.filter((u) => !u.admin)), teams: pick(teams) });
      onsaved();
    } catch (err) { error = err.message; }
  }
</script>

{#snippet levels(who)}
  <select class="level" aria-label="Access for {who.name}" bind:value={who.level}>
    <option value="none">no access</option><option value="view">view</option><option value="edit">view and edit</option>
  </select>
{/snippet}

<Modal title="Share {group.path}" {onclose}>
  <form onsubmit={save}>
    <p class="muted">Includes its subgroups. <b>View</b> = sees the hosts and connects. <b>View and edit</b> = also adds and changes them.</p>
    {#if users}
      <h2>People</h2>
      {#each users as u (u.id)}
        <div class="row">
          <span class="grow">{u.name} <span class="muted">{u.email}{u.also ? ` · has ${u.also}` : ""}</span></span>
          {#if u.admin}<span class="muted">administrator, always has access</span>{:else}{@render levels(u)}{/if}
        </div>
      {/each}
      <p class="muted">Someone missing? <a href="#/users" onclick={onclose}>Invite them on the Users page</a>, then share here.</p>
      {#if teams.length}
        <h2>Teams</h2>
        {#each teams as t (t.id)}
          <div class="row">
            <span class="grow">{t.name}{#if t.also} <span class="muted">has {t.also}</span>{/if}</span>
            {@render levels(t)}
          </div>
        {/each}
      {/if}
    {:else if !error}
      <p class="muted">Loading…</p>
    {/if}
    {#if error}<p class="error">{error}</p>{/if}
    <div class="row">
      <span class="grow"></span>
      <button type="button" onclick={onclose}>Cancel</button>
      <button class="primary" disabled={!users}>Save</button>
    </div>
  </form>
</Modal>
