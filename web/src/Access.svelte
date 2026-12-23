<!-- Permissions: pick a person or a team, tick what they may see, add and edit.
     Ticks that follow from a parent group or a team are shown greyed, with where they come from. -->
<script>
  import { api, tree } from "./lib.js";
  let { say, focus = "" } = $props();

  let data = $state(null), groups = $state([]), hosts = $state([]);
  let who = $state(""), draft = $state({}), saved = $state("{}");
  let query = $state("");
  let open = $state({});

  const list = $derived(tree(groups));
  const byId = $derived(new Map(list.map((g) => [g.id, g])));
  const subjects = $derived(data ? [
    ...data.users.map((u) => ({ ...u, key: `user:${u.id}`, kind: "user", title: `${u.name} (${u.email})` })),
    ...data.teams.map((t) => ({ ...t, key: `team:${t.id}`, kind: "team", title: `Team ${t.name}` })),
  ] : []);
  const subject = $derived(subjects.find((s) => s.key === who));
  const snapshot = (d) => JSON.stringify(Object.keys(d).sort().map((k) => [k, d[k].add, d[k].edit]));
  const dirty = $derived(snapshot(draft) !== saved);

  function pick(key) {
    who = key;
    const [kind, id] = key.split(":");
    draft = Object.fromEntries(data.grants.filter((g) => g.who === kind && g.who_id === Number(id))
      .map((g) => [`${g.what}:${g.id}`, { add: g.add, edit: g.edit }]));
    saved = snapshot(draft);
    // show the hosts where something is ticked on a single host
    for (const h of hosts) if (draft[`host:${h.id}`]) open[h.group_id] = true; // groups opened by hand stay open
  }
  function choose(e) {
    if (dirty && !confirm("Discard the unsaved ticks?")) { e.currentTarget.value = who; return; }
    pick(e.currentTarget.value);
  }

  async function load() {
    const [p, s] = await Promise.all([api("GET", "/permissions"), api("GET", "/sync")]);
    data = p; groups = s.groups; hosts = s.hosts;
    const first = p.users.find((u) => !u.admin) ?? p.users[0];
    pick(who || `user:${first.id}`);
  }
  $effect(() => { load().catch((e) => say(e.message)); });

  /** What the subject gets on a row from above it or from their teams, per column. */
  function inherited(what, row) {
    const out = {};
    const take = (grant, from) => {
      out.see ??= from;
      if (grant.add && what === "group") out.add ??= from;
      if (grant.edit) out.edit ??= from;
    };
    const chain = [];
    for (let g = byId.get(what === "group" ? row.parent : row.group_id); g; g = byId.get(g.parent)) chain.push(g);
    for (const g of chain) if (draft[`group:${g.id}`]) take(draft[`group:${g.id}`], `from ${g.name}`);
    for (const team of subject?.teams ?? []) {
      const name = data.teams.find((t) => t.id === team)?.name;
      const rows = [`${what}:${row.id}`, ...chain.map((g) => `group:${g.id}`)];
      for (const g of data.grants.filter((g) => g.who === "team" && g.who_id === team && rows.includes(`${g.what}:${g.id}`))) take(g, `via team ${name}`);
    }
    return out;
  }

  function tick(key, column, on) {
    if (column === "see" && !on) delete draft[key];
    else {
      draft[key] ??= { add: false, edit: false };
      if (column !== "see") draft[key][column] = on;
    }
  }

  async function save() {
    const [kind, id] = who.split(":");
    const grants = Object.entries(draft).map(([k, v]) => { const [what, n] = k.split(":"); return { what, id: Number(n), add: v.add, edit: v.edit }; });
    try {
      await api("PUT", "/permissions", { who: kind, who_id: Number(id), grants });
      await load();
      say(`Saved permissions for ${subject.title}`);
    } catch (e) { say(e.message); }
  }

  const matches = (h, q) => [h.label, h.address, ...h.tags].some((x) => x.toLowerCase().includes(q));
  const rows = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const out = [];
    const closed = new Set();
    for (const g of list) {
      const own = hosts.filter((h) => h.group_id === g.id);
      const named = q && g.path.toLowerCase().includes(q);
      const found = q ? (named ? own : own.filter((h) => matches(h, q))) : own;
      if (q && !named && !found.length) continue;
      out.push({ what: "group", item: g, depth: g.depth, hosts: own.length });
      if (q || open[g.id]) for (const h of found) out.push({ what: "host", item: h, depth: g.depth + 1 });
      else closed.add(g.id);
    }
    return out;
  });
</script>

<h1>Permissions</h1>
{#if data}
  <div class="row">
    <label class="check">Person or team
      <select class="level" value={who} onchange={choose}>
        {#each subjects as s (s.key)}<option value={s.key}>{s.title}{s.admin ? " · administrator" : ""}</option>{/each}
      </select>
    </label>
    <input class="grow" style="width:auto" type="search" placeholder="Filter groups and hosts…" bind:value={query} />
    <button class="primary" disabled={!dirty} onclick={save}>Save</button>
  </div>
  <p class="muted">
    {#if subject?.admin}Administrators always see, add and edit everything.
    {:else}<b>See</b> = sees it and connects. <b>Add</b> = new hosts and subgroups in a group. <b>Edit</b> = change and delete.
      A tick on a group covers everything inside it. Grey ticks come from a parent group or a team.{/if}
  </p>
  {#if rows.length}
    <div class="table-wrap">
      <table class="perm">
        <thead><tr><th>Group / host</th><th>See</th><th>Add</th><th>Edit</th></tr></thead>
        <tbody>
          {#each rows as r (`${r.what}:${r.item.id}`)}
            {@const key = `${r.what}:${r.item.id}`}
            {@const up = subject?.admin ? { see: "admin", add: "admin", edit: "admin" } : inherited(r.what, r.item)}
            {@const own = draft[key]}
            <tr class={[r.what, { focused: focus === `g-${r.item.id}` && r.what === "group" }]}>
              <td style:padding-left="{10 + r.depth * 20}px">
                {#if r.what === "group"}
                  <button class="caret" disabled={!r.hosts} aria-expanded={!!open[r.item.id]} title={r.hosts ? "Show its hosts" : "No hosts"}
                          onclick={() => (open[r.item.id] = !open[r.item.id])}>{open[r.item.id] || query ? "▾" : "▸"}</button>
                  <span class="dot" style:background={r.item.color || "#888"}></span><b>{r.item.name}</b>
                  <span class="muted">{r.hosts} {r.hosts === 1 ? "host" : "hosts"}</span>
                {:else}
                  {r.item.label} <span class="muted mono">{r.item.address}</span>
                {/if}
              </td>
              {#each ["see", "add", "edit"] as column}
                <td class="tick">
                  {#if column !== "add" || r.what === "group"}
                    <input type="checkbox" aria-label="{column} {r.what === "group" ? r.item.path : r.item.label}" title={up[column] ?? ""}
                           disabled={!!up[column]} checked={!!up[column] || (column === "see" ? !!own : !!own?.[column])}
                           onchange={(e) => tick(key, column, e.currentTarget.checked)} />
                    {#if up[column] && !subject?.admin}<div class="muted">{up[column]}</div>{/if}
                  {/if}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else}
    <p class="muted">{groups.length ? "Nothing matches." : "No groups yet: add one on the Hosts page."}</p>
  {/if}
{/if}
