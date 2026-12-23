<script>
  import { api } from "./lib.js";
  let { invite = "", onsignedin } = $props();

  let email = $state(""), password = $state(""), code = $state(""), name = $state("");
  let needCode = $state(false), error = $state(""), info = $state(null), busy = $state(false);

  $effect(() => {
    if (invite) api("POST", "/invite/info", { token: invite }).then((i) => (info = i)).catch((e) => (error = e.message));
  });

  async function submit(e) {
    e.preventDefault();
    error = "";
    busy = true;
    try {
      if (invite) {
        const { email } = await api("POST", "/invite/accept", { token: invite, name, password });
        await api("POST", "/login", { email, password });
        location.hash = "";
      } else {
        await api("POST", "/login", { email, password, code });
      }
      onsignedin();
    } catch (err) {
      needCode ||= !!err.data?.totp_required;
      error = err.message;
    }
    busy = false;
  }
</script>

<div class="center">
  <div class="card">
    <div class="row"><img src="/wing.png" width="36" height="36" alt="" /><h1>ChickenWing</h1></div>
    <form onsubmit={submit}>
      {#if invite}
        {#if info}
          <p class="muted">Create your account for <b>{info.email}</b>{info.admin ? " (administrator)" : ""}.</p>
          <label>Your name <input bind:value={name} required autocomplete="name" /></label>
          <label>Password (at least 12 characters) <input type="password" bind:value={password} required minlength="12" autocomplete="new-password" /></label>
        {/if}
      {:else}
        <label>E-mail <input type="email" bind:value={email} required autocomplete="username" /></label>
        <label>Password <input type="password" bind:value={password} required autocomplete="current-password" /></label>
        {#if needCode}
          <label>2FA code or recovery code <input bind:value={code} autocomplete="one-time-code" /></label>
        {/if}
      {/if}
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      {#if !invite || info}<button class="primary" disabled={busy}>{invite ? "Create account" : "Sign in"}</button>{/if}
      {#if invite}<a href="#/" onclick={() => (error = "")}>Sign in instead</a>{/if}
    </form>
  </div>
</div>
