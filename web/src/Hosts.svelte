<script>
  import { api, tree, subtree, sshConfig } from "./lib.js";
  import Modal from "./Modal.svelte";
  import Extras from "./Extras.svelte";
  let { me, say } = $props();

  let groups = $state([]), hosts = $state([]), snippets = $state([]), forwards = $state([]);
  let selected = $state(null), query = $state("");
  let hostForm = $state(null), groupForm = $state(null), error = $state("");

  const list = $derived(tree(groups));
  const byId = $derived(new Map(list.map((g) => [g.id, g])));
  const scope = $derived(selected ? subtree(groups, selected) : null);
  const current = $derived(selected ? byId.get(selected) : null);
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return hosts.filter((h) => (!scope || scope.has(h.group_id)) &&
      (!q || [h.label, h.address, h.user, ...h.tags, byId.get(h.group_id)?.path].some((x) => x?.toLowerCase().includes(q))));
  });
  const addable = $derived(list.filter((g) => g.can_add));

  // administrators see, above the hosts, who the selected group is shared with
  let who = $state("");
  $effect(() => {
    const id = selected;
    who = "";
    if (!id || !me.is_admin) return;
    api("GET", "/permissions").then((p) => {
      if (selected !== id) return;
      const chain = new Set();
      for (let g = byId.get(id); g; g = byId.get(g.parent)) chain.add(g.id);
      const has = (kind, x) => p.grants.some((g) => g.who === kind && g.who_id === x && g.what === "group" && chain.has(g.id));
      const names = [
        ...p.users.filter((u) => !u.admin && (has("user", u.id) || u.teams.some((t) => has("team", t)))).map((u) => u.name),
        ...p.teams.filter((t) => has("team", t.id)).map((t) => `team ${t.name}`),
      ];
      who = names.length ? `Shared with ${names.join(", ")}` : "Not shared yet: only administrators see all of it";
    }, () => {});
  });

  async function load() {
    const s = await api("GET", "/sync");
    groups = s.groups;
    hosts = s.hosts;
    snippets = s.snippets;
    forwards = s.forwards;
    if (selected && !groups.some((g) => g.id === selected)) selected = null;
  }
  $effect(() => { load().catch((e) => say(e.message)); });

  const newHost = () => (error = "", hostForm = { group_id: current?.can_add ? current.id : addable[0]?.id, label: "", address: "", user: "", port: null, jump: "", tags: "", notes: "" });
  const editHost = (h) => (error = "", hostForm = { ...h, tags: h.tags.join(", ") });
  const newGroup = () => (error = "", groupForm = { parent: current?.can_add ? current.id : null, name: "", color: "#f2994a", user: "", port: null, jump: "" });
  const editGroup = () => (error = "", groupForm = { ...current, color: current.color || "#f2994a" });

  async function save(e, kind, form) {
    e.preventDefault();
    const body = { ...form, port: form.port || null };
    if (kind === "hosts") body.tags = form.tags.split(",").map((t) => t.trim()).filter(Boolean);
    try {
      await api(form.id ? "PUT" : "POST", `/${kind}${form.id ? `/${form.id}` : ""}`, body);
      hostForm = groupForm = null;
      await load();
    } catch (err) { error = err.message; }
  }

  async function remove(kind, id, question) {
    if (!confirm(question)) return;
    try {
      await api("DELETE", `/${kind}/${id}`);
      hostForm = groupForm = null;
      await load();
    } catch (err) { error = err.message; }
  }

  function downloadConfig() {
    const url = URL.createObjectURL(new Blob([sshConfig(shown, byId)], { type: "text/plain" }));
    Object.assign(document.createElement("a"), { href: url, download: "chickenwing.conf" }).click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    say("Put the file in ~/.ssh and add this line at the top of ~/.ssh/config:\nInclude chickenwing.conf");
  }

  async function importFile(e) {
    const file = e.currentTarget.files[0];
    e.currentTarget.value = "";
    if (!file) return;
    try {
      const r = await api("POST", "/import", JSON.parse(await file.text()));
      say(`Imported ${r.hosts} hosts, ${r.groups} groups${r.skipped.length ? `, ${r.skipped.length} notes:\n${r.skipped.slice(0, 12).join("\n")}` : ""}`);
      await load();
    } catch (err) { say(`Import failed: ${err.message}`); }
  }
</script>

<div class="split">
  <nav class="tree">
    <button class={{ on: !selected }} onclick={() => (selected = null)}>All hosts <span class="muted">{hosts.length}</span></button>
    {#each list as g (g.id)}
      <button class={{ on: selected === g.id }} style:padding-left="{10 + g.depth * 16}px" onclick={() => (selected = g.id)}>
        <span class="dot" style:background={g.color || "#888"}></span>{g.name}
      </button>
    {/each}
    {#if me.is_admin || current?.can_add}<button onclick={newGroup}>＋ New {current?.can_add ? "subgroup" : "group"}</button>{/if}
  </nav>

  <section style="display:flex;flex-direction:column;gap:12px;min-width:0">
    <div class="row">
      <h1 class="grow">{current?.path ?? "All hosts"}</h1>
      {#if current && me.is_admin}<button class="primary" onclick={() => (location.hash = `/access/g-${current.id}`)}>Permissions…</button>{/if}
      {#if current?.can_edit}<button onclick={editGroup}>Edit group</button>{/if}
      {#if me.is_admin}
        <label class="check" title="A JSON export from the ChickenWing app. Logins, key paths and extra ssh arguments are left out.">
          <button type="button" onclick={(e) => e.currentTarget.nextElementSibling.click()}>Import app backup</button>
          <input type="file" accept=".json" onchange={importFile} hidden />
        </label>
      {/if}
      {#if shown.length}<button title="The hosts listed below, for the plain ssh command" onclick={downloadConfig}>Download ssh config</button>{/if}
      {#if addable.length}<button class="primary" onclick={newHost}>＋ New host</button>{/if}
    </div>
    {#if me.is_admin}
      <div class="muted">
        {#if current}{who}{:else if groups.length}Who may see, add and edit is set under <a href="#/access">Permissions</a>.{/if}
      </div>
    {/if}
    <input type="search" placeholder="Search name, address, user, tag, group…" bind:value={query} />
    {#if shown.length}
      <div class="table-wrap">
        <table>
          <thead><tr><th>Name</th><th>Address</th><th>User</th><th>Group</th><th></th></tr></thead>
          <tbody>
            {#each shown as h (h.id)}
              <tr>
                <td><b>{h.label}</b>{#if h.tags.length}<div class="muted">{h.tags.join(", ")}</div>{/if}</td>
                <td class="mono">{h.address}{h.port ? `:${h.port}` : ""}</td>
                <td class="mono">{h.user}</td>
                <td class="muted">{byId.get(h.group_id)?.path}</td>
                <td>{#if h.can_edit}<button onclick={() => editHost(h)}>Edit</button>{/if}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <p class="muted">{hosts.length ? "No hosts match." : me.is_admin ? "No hosts yet: add a group, then a host, or import a backup from the app." : "Nothing is shared with you yet. Ask an administrator to add you to a team."}</p>
    {/if}
    <Extras {snippets} {forwards} {hosts} {list} {byId} {scope} {current} onchange={load} />
  </section>
</div>

{#if hostForm}
  <Modal title={hostForm.id ? "Edit host" : "New host"} onclose={() => (hostForm = null)}>
    <form onsubmit={(e) => save(e, "hosts", hostForm)}>
      <label>Address <input bind:value={hostForm.address} required placeholder="web-01.example.org or 10.0.0.5" /></label>
      <label>Name <input bind:value={hostForm.label} placeholder="same as the address" /></label>
      <label>Group <select bind:value={hostForm.group_id}>{#each list.filter((g) => g.can_add || (hostForm.id && g.id === hostForm.group_id)) as g}<option value={g.id}>{g.path}</option>{/each}</select></label>
      <label>User <input bind:value={hostForm.user} placeholder="inherit (each member's own login or ssh config)" /></label>
      <label>Port <input type="number" min="1" max="65535" bind:value={hostForm.port} placeholder="22" /></label>
      <label>Jump host <input bind:value={hostForm.jump} placeholder="user@bastion:22" /></label>
      <label>Tags (comma separated) <input bind:value={hostForm.tags} /></label>
      <label>Notes (do not put passwords here) <textarea rows="3" bind:value={hostForm.notes}></textarea></label>
      {#if error}<p class="error">{error}</p>{/if}
      <div class="row">
        {#if hostForm.id}<button type="button" class="danger" onclick={() => remove("hosts", hostForm.id, `Delete ${hostForm.label}?`)}>Delete</button>{/if}
        <span class="grow"></span>
        <button type="button" onclick={() => (hostForm = null)}>Cancel</button>
        <button class="primary">Save</button>
      </div>
    </form>
  </Modal>
{/if}

{#if groupForm}
  <Modal title={groupForm.id ? "Edit group" : "New group"} onclose={() => (groupForm = null)}>
    <form onsubmit={(e) => save(e, "groups", groupForm)}>
      <label>Name <input bind:value={groupForm.name} required /></label>
      <label>Inside
        <select bind:value={groupForm.parent}>
          {#if me.is_admin || (groupForm.id && groupForm.parent === null)}<option value={null}>(top level)</option>{/if}
          {#each addable.filter((g) => !groupForm.id || !subtree(groups, groupForm.id).has(g.id)) as g}<option value={g.id}>{g.path}</option>{/each}
          {#if groupForm.parent && !byId.get(groupForm.parent)?.can_add}<option value={groupForm.parent}>{byId.get(groupForm.parent)?.path}</option>{/if}
        </select>
      </label>
      <label>Colour <input type="color" bind:value={groupForm.color} /></label>
      <p class="muted">Defaults for the hosts in this group (a host's own value wins):</p>
      <label>User <input bind:value={groupForm.user} /></label>
      <label>Port <input type="number" min="1" max="65535" bind:value={groupForm.port} /></label>
      <label>Jump host <input bind:value={groupForm.jump} /></label>
      {#if error}<p class="error">{error}</p>{/if}
      <div class="row">
        {#if groupForm.id}<button type="button" class="danger" onclick={() => remove("groups", groupForm.id, `Delete ${groupForm.name} with all its subgroups and hosts?`)}>Delete</button>{/if}
        <span class="grow"></span>
        <button type="button" onclick={() => (groupForm = null)}>Cancel</button>
        <button class="primary">Save</button>
      </div>
    </form>
  </Modal>
{/if}
