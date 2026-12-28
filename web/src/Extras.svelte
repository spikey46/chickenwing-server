<script>
  // Snippets and port forwardings that go with the shared groups and hosts
  import { api } from "./lib.js";
  import Modal from "./Modal.svelte";
  let { snippets, forwards, hosts, list, byId, scope, current, onchange } = $props();

  let form = $state(null), error = $state("");
  const hostById = $derived(new Map(hosts.map((h) => [h.id, h])));
  const inScope = (group) => !scope || scope.has(group);
  const shownSnippets = $derived(snippets.filter((s) => inScope(s.group_id)));
  const shownForwards = $derived(forwards.filter((f) => inScope(hostById.get(f.host_id)?.group_id)));
  const addable = $derived(list.filter((g) => g.can_add));
  const editable = $derived(hosts.filter((h) => h.can_edit && inScope(h.group_id)));

  const open = (what, values) => { error = ""; form = { what, ...values }; };
  async function save(e) {
    e.preventDefault();
    const { what, id, ...body } = form;
    body.port ||= 0;
    body.target_port ||= 0;
    try {
      await api(id ? "PUT" : "POST", `/${what}${id ? `/${id}` : ""}`, body);
      form = null;
      await onchange();
    } catch (err) { error = err.message; }
  }
  async function remove() {
    if (!confirm(`Delete ${form.name || "this forwarding"}?`)) return;
    try {
      await api("DELETE", `/${form.what}/${form.id}`);
      form = null;
      await onchange();
    } catch (err) { error = err.message; }
  }
</script>

{#if shownSnippets.length || addable.length}
  <div class="row">
    <h2 class="grow">Snippets</h2>
    {#if addable.length}<button onclick={() => open("snippets", { group_id: current?.can_add ? current.id : addable[0].id, name: "", text: "" })}>＋ New snippet</button>{/if}
  </div>
  {#if shownSnippets.length}
    <div class="table-wrap"><table>
      <thead><tr><th>Name</th><th>Command</th><th>Group</th><th></th></tr></thead>
      <tbody>
        {#each shownSnippets as s (s.id)}
          <tr>
            <td><b>{s.name}</b></td><td class="mono">{s.text}</td><td class="muted">{byId.get(s.group_id)?.path}</td>
            <td>{#if s.can_edit}<button onclick={() => open("snippets", s)}>Edit</button>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table></div>
  {:else}<p class="muted">Commands the team types often. The app offers them in a terminal with Ctrl+Shift+P.</p>{/if}
{/if}

{#if shownForwards.length || editable.length}
  <div class="row">
    <h2 class="grow">Port forwarding</h2>
    {#if editable.length}<button onclick={() => open("forwards", { host_id: editable[0].id, name: "", kind: "local", port: null, target_host: "", target_port: null })}>＋ New forwarding</button>{/if}
  </div>
  {#if shownForwards.length}
    <div class="table-wrap"><table>
      <thead><tr><th>Name</th><th>On the member's computer</th><th>Leads to</th><th>Through</th><th></th></tr></thead>
      <tbody>
        {#each shownForwards as f (f.id)}
          <tr>
            <td><b>{f.name}</b></td><td class="mono">127.0.0.1:{f.port}</td>
            <td class="mono">{f.kind === "dynamic" ? "SOCKS proxy" : `${f.target_host}:${f.target_port}`}</td>
            <td>{hostById.get(f.host_id)?.label}</td>
            <td>{#if f.can_edit}<button onclick={() => open("forwards", { ...f, target_port: f.target_port || null })}>Edit</button>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table></div>
  {:else}<p class="muted">Ports that lead through a host, such as a database only it can reach. Each member starts them in the app.</p>{/if}
{/if}

{#if form}
  <Modal title={`${form.id ? "Edit" : "New"} ${form.what === "snippets" ? "snippet" : "forwarding"}`} onclose={() => (form = null)}>
    <form onsubmit={save}>
      {#if form.what === "snippets"}
        <label>Command (one line; do not put passwords here) <input class="mono" bind:value={form.text} required placeholder="journalctl -fu nginx" /></label>
        <label>Name <input bind:value={form.name} placeholder="same as the command" /></label>
        <label>Group <select bind:value={form.group_id}>{#each list.filter((g) => g.can_add || (form.id && g.id === form.group_id)) as g}<option value={g.id}>{g.path}</option>{/each}</select></label>
        <p class="muted">The app only types it; the member presses Enter.</p>
      {:else}
        <label>Kind
          <select bind:value={form.kind}>
            <option value="local">A port that leads to one service</option>
            <option value="dynamic">SOCKS proxy: a browser goes out through the host</option>
          </select>
        </label>
        <label>Through <select bind:value={form.host_id}>{#each hosts.filter((h) => h.can_edit) as h}<option value={h.id}>{h.label}</option>{/each}</select></label>
        <label>Port on the member's computer <input type="number" min="1" max="65535" bind:value={form.port} required placeholder="8080" /></label>
        {#if form.kind === "local"}
          <label>Target, as seen from the host <input bind:value={form.target_host} placeholder="127.0.0.1" /></label>
          <label>Target port <input type="number" min="1" max="65535" bind:value={form.target_port} required placeholder="5432" /></label>
        {/if}
        <label>Name <input bind:value={form.name} placeholder="optional" /></label>
      {/if}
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
