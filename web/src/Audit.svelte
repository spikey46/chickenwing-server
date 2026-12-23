<script>
  import { api, when } from "./lib.js";
  let { say } = $props();
  let rows = $state([]), query = $state("");
  $effect(() => { api("GET", "/audit").then((r) => (rows = r)).catch((e) => say(e.message)); });
  const shown = $derived(rows.filter((r) => `${r.who} ${r.action} ${r.detail}`.toLowerCase().includes(query.toLowerCase())));
</script>

<h1>Audit log</h1>
<input type="search" placeholder="Filter (last 500 entries)…" bind:value={query} />
<div class="table-wrap">
  <table>
    <thead><tr><th>When</th><th>Who</th><th>What</th><th>Detail</th></tr></thead>
    <tbody>
      {#each shown as r}
        <tr><td class="muted">{when(r.ts)}</td><td>{r.who}</td><td>{r.action}</td><td class="mono">{r.detail}</td></tr>
      {/each}
    </tbody>
  </table>
</div>
