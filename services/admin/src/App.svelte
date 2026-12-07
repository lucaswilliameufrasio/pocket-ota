<script lang="ts">
  type AppEntry = {
    id: number
    slug: string
    name: string
    platforms: ('ios' | 'android')[]
    channels: string[]
  }

  type Release = {
    id: number
    app: string
    platform: 'ios' | 'android'
    channel: string
    version: string
    minNative: number
    sha256: string
    size: number
    mandatory: boolean
    notes: string | null
    url: string
    publishedAt: string
  }

  let token = $state(localStorage.getItem('ota-token') ?? 'dev-admin-token')
  let apps = $state<AppEntry[]>([])
  let releases = $state<Release[]>([])
  let status = $state<{ kind: 'ok' | 'error'; text: string } | null>(null)
  let busy = $state(false)
  let loading = $state(true)
  let file = $state<File | null>(null)
  let fileKey = $state(0)
  let errors = $state<Record<string, string>>({})

  let register = $state({ slug: '', name: '', platforms: ['ios'] as string[], channels: 'stable,beta' })
  let registerErrors = $state<Record<string, string>>({})

  let form = $state({
    app: '',
    platform: 'ios' as 'ios' | 'android',
    channel: 'stable',
    version: '',
    minNative: 1,
    notes: '',
    mandatory: false,
  })

  const currentApp = $derived(apps.find((app) => app.slug === form.app) ?? null)
  const platforms = $derived(currentApp?.platforms ?? [])
  const channels = $derived(currentApp?.channels ?? [])
  const manifestUrl = $derived(
    form.app === ''
      ? ''
      : `/v1/apps/${form.app}/manifest/${form.platform}?channel=${form.channel}&native=${form.minNative}&version=0.0.0`,
  )

  function authHeaders() {
    return { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json', Accept: 'application/json' }
  }

  function pickApp(slug: string) {
    form.app = slug
    const app = apps.find((entry) => entry.slug === slug)
    if (app === undefined) {
      return
    }
    if (!app.platforms.includes(form.platform)) {
      form.platform = app.platforms[0]
    }
    if (!app.channels.includes(form.channel)) {
      form.channel = app.channels[0]
    }
  }

  async function load() {
    const response = await fetch('/v1/releases', { headers: { Authorization: `Bearer ${token}` } })
    const appsResponse = await fetch('/v1/apps', { headers: { Authorization: `Bearer ${token}` } })
    if (!response.ok || !appsResponse.ok) {
      status = { kind: 'error', text: `Falha ao carregar (${response.status}/${appsResponse.status}). Confira o token.` }
      return
    }
    releases = (await response.json()).data
    apps = (await appsResponse.json()).data
    loading = false
    if (form.app === '' && apps.length > 0) {
      pickApp(apps[0].slug)
    }
  }

  function fieldErrors(payload: { errors?: Record<string, string[]> }): Record<string, string> {
    const mapped: Record<string, string> = {}
    for (const [field, messages] of Object.entries(payload.errors ?? {})) {
      mapped[field] = messages[0]
    }
    return mapped
  }

  async function createApp(event: SubmitEvent) {
    event.preventDefault()
    registerErrors = {}
    const trimmed = register.name.trim()
    if (trimmed === '') {
      registerErrors = { name: 'Dê um nome ao app.' }
      return
    }
    const channelsList = register.channels
      .split(',')
      .map((channel) => channel.trim())
      .filter((channel) => channel !== '')
    if (channelsList.length === 0) {
      registerErrors = { channels: 'Informe pelo menos um canal.' }
      return
    }
    busy = true
    try {
      const response = await fetch('/v1/apps', {
        method: 'POST',
        headers: authHeaders(),
        body: JSON.stringify({
          slug:
            register.slug.trim() ||
            trimmed
              .toLowerCase()
              .normalize('NFD')
              .replace(/[\u0300-\u036f]/g, '')
              .replace(/[^a-z0-9]+/g, '-')
              .replace(/(^-|-$)/g, ''),
          name: trimmed,
          platforms: register.platforms,
          channels: channelsList,
        }),
      })
      const payload = await response.json()
      if (!response.ok) {
        registerErrors = fieldErrors(payload)
        status = { kind: 'error', text: payload.message ?? `Erro ${response.status}` }
        return
      }
      status = { kind: 'ok', text: `App ${payload.data.slug} cadastrado.` }
      register = { slug: '', name: '', platforms: ['ios'], channels: 'stable,beta' }
      await load()
      pickApp(payload.data.slug)
    } finally {
      busy = false
    }
  }

  async function publish(event: SubmitEvent) {
    event.preventDefault()
    errors = {}
    const local: Record<string, string> = {}
    if (form.app === '') {
      local.app = 'Cadastre e escolha um app.'
    }
    if (!/^\d+\.\d+\.\d+$/.test(form.version.trim())) {
      local.version = 'Use versão semântica, como 1.2.0.'
    }
    if (file === null) {
      local.file = 'Anexe o bundle .hbc gerado pelo nitro-ui bundle.'
    }
    if (Object.keys(local).length > 0) {
      errors = local
      return
    }

    busy = true
    status = { kind: 'ok', text: 'Enviando artefato…' }
    try {
      const data = new FormData()
      data.append('file', file as File)
      const uploaded = await fetch('/artifacts', {
        method: 'POST',
        headers: { authorization: `Bearer ${token.trim()}` },
        body: data,
      })
      if (!uploaded.ok) {
        throw new Error(`artifactd respondeu ${uploaded.status}`)
      }
      const artifact = await uploaded.json()

      status = { kind: 'ok', text: 'Registrando release…' }
      const response = await fetch('/v1/releases', {
        method: 'POST',
        headers: authHeaders(),
        body: JSON.stringify({
          app: form.app,
          platform: form.platform,
          channel: form.channel,
          version: form.version.trim(),
          minNative: form.minNative,
          sha256: artifact.sha256,
          size: artifact.size,
          notes: form.notes,
          mandatory: form.mandatory,
        }),
      })
      const payload = await response.json()
      if (!response.ok) {
        errors = fieldErrors(payload)
        status = { kind: 'error', text: payload.message ?? `Erro ${response.status}` }
        return
      }
      localStorage.setItem('ota-token', token)
      status = { kind: 'ok', text: `Publicado ${payload.data.app} ${payload.data.platform} ${payload.data.version}.` }
      form.version = ''
      form.notes = ''
      file = null
      fileKey += 1
      await load()
    } catch (error) {
      status = { kind: 'error', text: `Erro: ${error instanceof Error ? error.message : String(error)}` }
    } finally {
      busy = false
    }
  }

  async function remove(id: number, label: string) {
    if (!confirm(`Remover ${label}? Os clientes voltam para a versão anterior.`)) {
      return
    }
    const response = await fetch(`/v1/releases/${id}`, {
      method: 'DELETE',
      headers: { Authorization: `Bearer ${token}` },
    })
    status = response.ok
      ? { kind: 'ok', text: `${label} removida.` }
      : { kind: 'error', text: `Falha ao remover (${response.status}).` }
    if (response.ok) {
      await load()
    }
  }

  $effect(() => {
    void load()
  })
</script>

<main>
  <header class="topbar">
    <div>
      <div class="micro">pocket ota · control plane</div>
      <h1>Updates sem build</h1>
    </div>
    <div class="stats">
      <div><span class="micro">apps</span><strong>{loading ? '—' : apps.length}</strong></div>
      <div><span class="micro">releases</span><strong>{loading ? '—' : releases.length}</strong></div>
      <div><span class="micro">última</span><strong>{loading || !releases[0] ? '—' : new Date(releases[0].publishedAt).toLocaleDateString('pt-BR')}</strong></div>
    </div>
  </header>

  <div class="layout">
    <section class="card" aria-labelledby="apps-title">
      <div class="head">
        <h2 id="apps-title">Apps</h2>
        <span class="micro">{apps.length} cadastrados</span>
      </div>

      <ul class="apps" aria-busy={loading}>
        {#if loading}
          <li class="skeleton" aria-hidden="true"></li>
          <li class="skeleton" aria-hidden="true"></li>
          <li class="skeleton short" aria-hidden="true"></li>
        {/if}
        {#each apps as app (app.slug)}
          <li>
            <button class="app-row" class:selected={form.app === app.slug} onclick={() => pickApp(app.slug)}>
              <span class="app-name">{app.name}</span>
              <span class="app-meta">{app.slug} · {app.platforms.join(' / ')} · {app.channels.join(' / ')}</span>
            </button>
          </li>
        {:else}
          {#if !loading}
            <li class="empty">Nenhum app cadastrado. O primeiro cadastro libera a publicação.</li>
          {/if}
        {/each}
      </ul>

      <form class="stack" onsubmit={createApp} novalidate>
        <h3>Cadastrar app</h3>
        <label for="app-name">Nome</label>
        <input id="app-name" bind:value={register.name} placeholder="Roleta de Bar" aria-describedby="app-name-err" />
        <p class="err" id="app-name-err">{registerErrors.name ?? ''}</p>

        <label for="app-slug">Slug <span class="hint">opcional</span></label>
        <input id="app-slug" bind:value={register.slug} placeholder="roleta" aria-describedby="app-slug-err" />
        <p class="err" id="app-slug-err">{registerErrors.slug ?? ''}</p>

        <fieldset>
          <legend>Plataformas</legend>
          <label class="check"><input type="checkbox" value="ios" bind:group={register.platforms} /> iOS</label>
          <label class="check"><input type="checkbox" value="android" bind:group={register.platforms} /> Android</label>
        </fieldset>

        <label for="app-channels">Canais</label>
        <input id="app-channels" bind:value={register.channels} placeholder="stable,beta" aria-describedby="app-channels-err" />
        <p class="err" id="app-channels-err">{registerErrors.channels ?? ''}</p>

        <button type="submit" disabled={busy}>cadastrar app</button>
      </form>
    </section>

    <div class="right">
      <section class="card" aria-labelledby="publish-title">
        <div class="head">
          <h2 id="publish-title">Publicar release</h2>
          <span class="micro">só bytecode: mudança nativa exige build na loja</span>
        </div>
        {#if manifestUrl}
          <div class="manifest-row">
            <span class="micro">o cliente chama</span>
            <code class="manifest" title="o cliente chama exatamente esta URL">{manifestUrl}</code>
          </div>
        {/if}

        {#if apps.length === 0}
          <p class="empty">Cadastre um app na coluna ao lado para liberar a publicação.</p>
        {:else}
          <form class="grid" onsubmit={publish} novalidate>
            <div class="field">
              <label for="rel-app">App</label>
              <select id="rel-app" bind:value={form.app} onchange={(event) => pickApp(event.currentTarget.value)} aria-describedby="rel-app-err">
                {#each apps as app (app.slug)}
                  <option value={app.slug}>{app.name}</option>
                {/each}
              </select>
              <p class="err" id="rel-app-err">{errors.app ?? ''}</p>
            </div>

            <div class="field">
              <label for="rel-platform">Plataforma</label>
              <select id="rel-platform" bind:value={form.platform} aria-describedby="rel-platform-err">
                {#each platforms as platform (platform)}
                  <option value={platform}>{platform}</option>
                {/each}
              </select>
              <p class="err" id="rel-platform-err">{errors.platform ?? ''}</p>
            </div>

            <div class="field">
              <label for="rel-channel">Canal</label>
              <select id="rel-channel" bind:value={form.channel} aria-describedby="rel-channel-err">
                {#each channels as channel (channel)}
                  <option value={channel}>{channel}</option>
                {/each}
              </select>
              <p class="err" id="rel-channel-err">{errors.channel ?? ''}</p>
            </div>

            <div class="field">
              <label for="rel-version">Versão</label>
              <input id="rel-version" bind:value={form.version} placeholder="1.2.0" aria-describedby="rel-version-err" />
              <p class="err" id="rel-version-err">{errors.version ?? ''}</p>
            </div>

            <div class="field">
              <label for="rel-native">Native mínimo</label>
              <input id="rel-native" type="number" min="0" bind:value={form.minNative} aria-describedby="rel-native-err" />
              <p class="err" id="rel-native-err">{errors.minNative ?? ''}</p>
            </div>

            <div class="field wide">
              <span class="label" id="rel-file-label">Bundle .hbc</span>
              <label class="dropzone" for="rel-file" aria-describedby="rel-file-err" class:has-file={file !== null}>
                {#key fileKey}
                  <input
                    id="rel-file"
                    type="file"
                    accept=".hbc,.js"
                    onchange={(event) => (file = event.currentTarget.files?.[0] ?? null)}
                  />
                {/key}
                <span class="dz-icon" aria-hidden="true">↓</span>
                <span class="dz-text">{file === null ? 'arraste ou escolha o arquivo' : file.name}</span>
                <span class="dz-meta">{file === null ? 'main.hbc gerado por nitro-ui bundle' : `${Math.round(file.size / 1024)} KB`}</span>
              </label>
              <p class="err" id="rel-file-err">{errors.file ?? ''}</p>
            </div>

            <div class="field wide">
              <label for="rel-notes">Notas <span class="hint">opcional</span></label>
              <input id="rel-notes" bind:value={form.notes} placeholder="o que mudou nesta versão" />
            </div>

            <div class="field wide actions">
              <label class="check"><input type="checkbox" bind:checked={form.mandatory} /> obrigatória</label>
              <label class="token" for="rel-token">Token
                <input id="rel-token" type="password" bind:value={token} />
              </label>
              <button type="submit" disabled={busy}>{busy ? 'publicando…' : 'publicar'}</button>
            </div>
          </form>
        {/if}

        <p class="status" role="status" aria-live="polite" data-kind={status?.kind ?? ''}>{status?.text ?? ''}</p>
      </section>

      <section class="card" aria-labelledby="releases-title">
        <div class="head">
          <h2 id="releases-title">Releases</h2>
          <span class="micro">a mais recente por canal vence o manifesto</span>
        </div>
        {#if releases.length === 0}
          <p class="empty">Nenhuma release ainda. O primeiro bundle publicado abre a lista.</p>
        {:else}
          <table>
            <thead>
              <tr><th>app</th><th>plat</th><th>canal</th><th>versão</th><th>native</th><th>bytes</th><th>sha256</th><th>publicado</th><th></th></tr>
            </thead>
            <tbody>
              {#each releases as release (release.id)}
                <tr>
                  <td>{release.app}</td>
                  <td>{release.platform}</td>
                  <td>{release.channel}</td>
                  <td><strong>{release.version}</strong>{release.mandatory ? ' · obrigatória' : ''}</td>
                  <td>≥ {release.minNative}</td>
                  <td>{release.size.toLocaleString('pt-BR')}</td>
                  <td><a href={release.url} target="_blank" rel="noreferrer" title={release.sha256}>{release.sha256.slice(0, 10)}…</a></td>
                  <td>{new Date(release.publishedAt).toLocaleString('pt-BR')}</td>
                  <td><button class="ghost small" onclick={() => remove(release.id, `${release.app} ${release.platform} ${release.version}`)}>remover</button></td>
                </tr>
              {/each}
            </tbody>
          </table>
        {/if}
      </section>
    </div>
  </div>
</main>

<style>
  main {
    max-width: 1180px;
    margin: 0 auto;
    padding: 32px 24px 64px;
    display: grid;
    gap: 20px;
  }
  .topbar {
    display: flex;
    justify-content: space-between;
    align-items: end;
    gap: 24px;
    flex-wrap: wrap;
  }
  h1 {
    font-size: 34px;
    margin-top: 4px;
  }
  h2 {
    font-size: 18px;
  }
  h3 {
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--ink-soft);
    margin: 4px 0 0;
  }
  .stats {
    display: flex;
    gap: 20px;
  }
  .stats div {
    display: grid;
    gap: 2px;
  }
  .stats strong {
    font-size: 22px;
    font-variant-numeric: tabular-nums;
  }
  .layout {
    display: grid;
    grid-template-columns: 320px minmax(0, 1fr);
    gap: 20px;
    align-items: start;
  }
  .right {
    display: grid;
    gap: 20px;
    min-width: 0;
  }
  @media (max-width: 900px) {
    .layout {
      grid-template-columns: 1fr;
    }
  }
  .card {
    display: grid;
    gap: 14px;
  }
  .head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .manifest-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    background: var(--canvas);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 8px 10px;
  }
  .skeleton {
    height: 54px;
    border-radius: 14px;
    background: linear-gradient(90deg, #efe7d7 25%, #f6f0e4 37%, #efe7d7 63%);
    background-size: 400% 100%;
    animation: shimmer 1.4s ease infinite;
  }
  .skeleton.short {
    width: 60%;
  }
  @keyframes shimmer {
    0% { background-position: 100% 0; }
    100% { background-position: 0 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    .skeleton { animation: none; }
  }
  .label {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-soft);
  }
  .dropzone {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 14px 16px;
    border: 1px dashed #cdbfa4;
    border-radius: 14px;
    background: var(--canvas);
    cursor: pointer;
    min-height: 56px;
  }
  .dropzone.has-file {
    border-style: solid;
    border-color: #7fbf9a;
    background: #f1f8f2;
  }
  .dropzone input {
    display: none;
  }
  .dz-icon {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: var(--surface);
    border: 1px solid var(--line);
    font-weight: 700;
  }
  .dz-text {
    font-weight: 600;
  }
  .dz-meta {
    margin-left: auto;
    font-size: 11px;
    color: var(--ink-soft);
  }
  .manifest {
    font-size: 11px;
    color: var(--ink-soft);
    background: var(--canvas);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 4px 8px;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .apps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .app-row {
    all: unset;
    display: grid;
    gap: 2px;
    width: 100%;
    padding: 10px 12px;
    border-radius: 14px;
    border: 1px solid var(--line);
    background: var(--surface);
    cursor: pointer;
  }
  .app-row:hover {
    border-color: var(--ink-soft);
  }
  .app-row.selected {
    border-color: var(--primary);
    background: #fdf0ee;
  }
  .app-row:focus-visible,
  input:focus-visible,
  select:focus-visible,
  button:focus-visible,
  a:focus-visible {
    outline: 2px solid var(--primary);
    outline-offset: 2px;
  }
  .app-name {
    font-weight: 700;
  }
  .app-meta {
    font-size: 11px;
    color: var(--ink-soft);
  }
  .stack {
    display: grid;
    gap: 4px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px 14px;
  }
  @media (max-width: 700px) {
    .grid {
      grid-template-columns: 1fr;
    }
  }
  .field {
    display: grid;
    gap: 4px;
    min-width: 0;
  }
  .wide {
    grid-column: 1 / -1;
  }
  label,
  legend {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--ink-soft);
    padding: 0;
  }
  .hint {
    text-transform: none;
    letter-spacing: 0;
    font-weight: 400;
  }
  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    gap: 16px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    text-transform: none;
    letter-spacing: 0;
    font-size: 14px;
    color: var(--ink);
    min-height: 44px;
  }
  .check input {
    width: 18px;
    height: 18px;
  }
  button {
    min-height: 44px;
  }
  button.ghost.small {
    min-height: 32px;
    padding: 4px 12px;
    font-size: 12px;
    color: var(--primary);
    border-color: #f0c9c3;
  }
  .err {
    margin: 0;
    min-height: 16px;
    font-size: 11px;
    font-weight: 600;
    color: var(--primary);
  }
  .status {
    margin: 0;
    min-height: 20px;
    font-size: 13px;
    font-weight: 600;
  }
  .status[data-kind='error'] {
    color: var(--primary);
  }
  .status[data-kind='ok'] {
    color: #1f7a4d;
  }
  .empty {
    margin: 0;
    color: var(--ink-soft);
    font-size: 13px;
  }
  .actions {
    display: flex;
    align-items: end;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
  }
  .token {
    display: grid;
    gap: 4px;
    flex: 1;
    min-width: 180px;
    max-width: 260px;
    text-transform: uppercase;
  }
  a {
    color: var(--primary);
    font-weight: 600;
  }
</style>
