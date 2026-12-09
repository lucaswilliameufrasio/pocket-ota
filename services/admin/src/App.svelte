<script lang="ts">
  import { onMount, tick } from 'svelte'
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
    publishedBy: string | null
  }

  type Adoption = {
    launches: number
    versions: { platform: string; version: string; hits: number }[]
  }

  type AuthOptions = {
    token: boolean
    magic: boolean
    social: string[]
    muira: boolean
  }

  const initialToken = localStorage.getItem('ota-token') ?? 'dev-admin-token'
  let token = $state(initialToken)
  let apps = $state<AppEntry[]>([])
  let releases = $state<Release[]>([])
  let status = $state<{ kind: 'ok' | 'error'; text: string } | null>(null)
  let busy = $state(false)
  let loading = $state(true)
  let file = $state<File | null>(null)
  let loadError = $state<string | null>(null)
  let accessInput = $state(initialToken)
  let accessError = $state<string | null>(null)
  let heading = $state<HTMLHeadingElement>()
  let releaseFilter = $state('')
  let authOptions = $state<AuthOptions | null>(null)
  let authLoading = $state(true)
  let authError = $state(false)
  let loadedOnce = $state(false)
  let identity = $state<{ mode: string; email?: string | null; provider?: string | null } | null>(null)
  let magicEmail = $state('')
  let magicSent = $state(false)
  let adoption = $state<Adoption | null>(null)
  let adoptionApp = $state('')
  let adoptionError = $state<string | null>(null)
  let adoptionRequest = 0
  let confirming = $state(false)
  let confirmButton = $state<HTMLButtonElement>()
  let removeTrigger = $state<HTMLButtonElement>()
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

  async function loadAuth() {
    authLoading = true
    authError = false
    try {
      const options = await fetch('/v1/auth/options')
      if (!options.ok) {
        authOptions = null
        authError = true
      } else {
        authOptions = await options.json()
      }
    } catch {
      authOptions = null
      authError = true
    } finally {
      authLoading = false
    }

    if (token.trim() === '') {
      identity = null
      return
    }

    try {
      const me = await fetch('/v1/auth/me', { headers: authHeaders() })
      identity = me.ok ? await me.json() : null
    } catch {
      identity = null
    }
  }

  async function requestMagic(event: SubmitEvent) {
    event.preventDefault()
    magicSent = false
    try {
      const response = await fetch('/v1/auth/magic', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ email: magicEmail }),
      })
      magicSent = response.ok
      if (!response.ok) status = { kind: 'error', text: 'Não foi possível pedir o link.' }
    } catch {
      status = { kind: 'error', text: 'Não foi possível pedir o link.' }
    }
  }

  async function loadAdoption(slug: string) {
    const request = ++adoptionRequest
    adoptionApp = slug
    adoption = null
    adoptionError = null
    if (slug === '') return
    try {
      const response = await fetch(`/v1/apps/${encodeURIComponent(slug)}/adoption`, { headers: authHeaders() })
      const data = response.ok ? (await response.json()).data : null
      if (request !== adoptionRequest) return
      if (!response.ok) {
        adoptionError = `Falha ao carregar a adoção (${response.status}).`
        return
      }
      adoption = data
    } catch {
      if (request === adoptionRequest) adoptionError = 'Não foi possível conectar ao servidor.'
    }
  }

  async function load() {
    loading = true
    loadError = null
    try {
      const headers = authHeaders()
      const [releasesResponse, appsResponse] = await Promise.all([
        fetch('/v1/releases', { headers }), fetch('/v1/apps', { headers }),
      ])
      if (!releasesResponse.ok || !appsResponse.ok) {
        const unauthorized = [releasesResponse.status, appsResponse.status].some(code => code === 401 || code === 403)
        loadError = unauthorized ? 'O token não tem acesso. Confira o token e tente novamente.' : 'Não foi possível carregar os dados. Tente novamente.'
        return false
      }
      releases = (await releasesResponse.json()).data
      apps = (await appsResponse.json()).data
      if (screen === 'adoption' && adoptionApp === '') {
        void loadAdoption(apps[0]?.slug ?? '')
      }
      if (screen === 'publish' && appQuery && apps.some(app => app.slug === appQuery)) {
        pickApp(appQuery)
      } else if (!apps.some(app => app.slug === form.app)) {
        pickApp(apps[0]?.slug ?? '')
      }
      return true
    } catch {
      loadError = 'Não foi possível conectar ao servidor. Tente novamente.'
      return false
    } finally {
      loading = false
      loadedOnce = true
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
      await focusInvalid()
      return
    }
    const channelsList = register.channels
      .split(',')
      .map((channel) => channel.trim())
      .filter((channel) => channel !== '')
    if (channelsList.length === 0) {
      registerErrors = { channels: 'Informe pelo menos um canal.' }
      await focusInvalid()
      return
    }
    if (register.platforms.length === 0) {
      registerErrors = { platforms: 'Escolha pelo menos uma plataforma.' }
      await focusInvalid()
      return
    }
    busy = true
    status = null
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
        await focusInvalid()
        return
      }
      status = { kind: 'ok', text: `App ${payload.data.slug} cadastrado.` }
      register = { slug: '', name: '', platforms: ['ios'], channels: 'stable,beta' }
      await load()
      window.location.hash = '/apps'
    } catch {
      status = { kind: 'error', text: 'Não foi possível confirmar o cadastro. Verifique a lista de apps antes de tentar novamente.' }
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
    if (!Number.isSafeInteger(form.minNative) || form.minNative < 0) {
      local.minNative = 'Informe um número inteiro a partir de zero.'
    }
    if (file === null) {
      local.file = 'Anexe o bundle .hbc gerado pelo nitro-ui bundle.'
    }
    if (Object.keys(local).length > 0) {
      errors = local
      await focusInvalid()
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
        await focusInvalid()
        return
      }
      localStorage.setItem('ota-token', token)
      status = { kind: 'ok', text: `Publicado ${payload.data.app} ${payload.data.platform} ${payload.data.version}.` }
      form.version = ''
      form.notes = ''
      file = null
      await load()
      const release = payload.data
      window.location.hash = release.id ? `/releases/${release.id}` : '/releases'
    } catch (error) {
      status = { kind: 'error', text: `Erro: ${error instanceof Error ? error.message : String(error)}` }
    } finally {
      busy = false
    }
  }

  type Screen = 'apps' | 'register' | 'publish' | 'releases' | 'detail' | 'adoption' | 'access' | 'unknown'
  let screen = $state<Screen>('apps')
  let releaseId = $state<number | null>(null)
  let appQuery = $state('')
  const currentRelease = $derived(releases.find(item => item.id === releaseId))
  const visibleReleases = $derived(releases.filter(item => !releaseFilter || item.app === releaseFilter))
  const nav = [
    { path: '#/apps', label: 'Apps', screens: ['apps', 'register'] },
    { path: '#/releases', label: 'Histórico', screens: ['releases', 'detail'] },
    { path: '#/publish', label: 'Publicar', screens: ['publish'] },
    { path: '#/adoption', label: 'Adoção', screens: ['adoption'] },
    { path: '#/access', label: 'Acesso', screens: ['access'] },
  ]
  const titles: Record<Screen, string> = {
    apps: 'Apps', register: 'Cadastrar app', publish: 'Publicar release', releases: 'Histórico de releases',
    detail: 'Detalhes da release', adoption: 'Adoção por versão', access: 'Acesso ao painel',
    unknown: 'Página não encontrada',
  }
  const paths = new Map<string, Screen>([
    ['/apps', 'apps'], ['/apps/new', 'register'], ['/publish', 'publish'], ['/releases', 'releases'],
    ['/adoption', 'adoption'], ['/access', 'access'],
  ])

  async function syncRoute(moveFocus: boolean) {
    const [path, query] = (window.location.hash.slice(1) || '/apps').split('?')
    const match = /^\/releases\/(\d+)$/.exec(path)
    screen = match ? 'detail' : (paths.get(path) ?? 'unknown')
    releaseId = match ? Number(match[1]) : null
    appQuery = new URLSearchParams(query).get('app') ?? ''
    confirming = false

    const params = new URLSearchParams(query)
    const incoming = params.get('token')
    if (screen === 'access' && incoming) {
      token = incoming
      accessInput = incoming
      localStorage.setItem('ota-token', incoming)
      status = { kind: 'ok', text: 'Acesso confirmado.' }
      window.history.replaceState(null, '', '#/acesso')
      void load()
      void loadAuth()
    }
    const erro = params.get('erro')
    if (screen === 'access' && erro) {
      status = {
        kind: 'error',
        text:
          erro === 'link'
            ? 'Link inválido ou expirado. Peça outro.'
            : erro === 'email'
              ? 'O provedor não confirmou seu e-mail.'
              : 'Não foi possível entrar. Tente de novo.',
      }
      window.history.replaceState(null, '', '#/acesso')
    }

    if (screen !== 'access' && !loadedOnce && !loading) void load()
    if (screen === 'publish' && appQuery && apps.some(app => app.slug === appQuery)) pickApp(appQuery)
    if (screen === 'adoption' && apps.length > 0) {
      void loadAdoption(apps.some(app => app.slug === adoptionApp) ? adoptionApp : apps[0].slug)
    }
    if (moveFocus) {
      await tick()
      heading?.focus({ preventScroll: true })
      if (screen !== 'releases' && screen !== 'apps') window.scrollTo(0, 0)
    }
  }

  async function focusInvalid() {
    await tick()
    document.querySelector<HTMLElement>('main [aria-invalid="true"]')?.focus()
  }

  async function saveAccess(event: SubmitEvent) {
    event.preventDefault()
    token = accessInput.trim()
    status = null
    accessError = null
    if (await load()) {
      localStorage.setItem('ota-token', token)
      status = { kind: 'ok', text: 'Acesso confirmado.' }
      void loadAuth()
      window.location.hash = '/apps'
    } else {
      accessError = loadError ?? 'Não foi possível validar o token. Tente novamente.'
    }
  }

  async function remove(release: Release) {
    busy = true
    status = null
    try {
      const response = await fetch(`/v1/releases/${release.id}`, { method: 'DELETE', headers: authHeaders() })
      if (!response.ok) {
        status = { kind: 'error', text: `Falha ao remover (${response.status}).` }
        return
      }
      status = { kind: 'ok', text: `Release ${release.version} removida.` }
      await load()
      window.location.hash = '/releases'
    } catch {
      status = { kind: 'error', text: 'Não foi possível confirmar a remoção. Atualize o histórico antes de tentar novamente.' }
    } finally {
      busy = false
    }
  }

  const date = new Intl.DateTimeFormat('pt-BR', { dateStyle: 'short', timeStyle: 'short' })
  const number = new Intl.NumberFormat('pt-BR')

  onMount(() => {
    void syncRoute(false)
    void loadAuth()
    if (screen === 'access') loading = false
    else void load()
  })
</script>

<svelte:window onhashchange={() => void syncRoute(true)} />
<a class="skip" href="#main-content" onclick={event => { event.preventDefault(); heading?.focus() }}>Pular para o conteúdo</a>
<header class="shell">
  <a href="#/apps" class="brand"><span aria-hidden="true">↗</span> Pocket OTA</a>
  <nav aria-label="Navegação principal">
    {#each nav as item (item.path)}
      <a href={item.path} aria-current={item.screens.includes(screen) ? 'page' : undefined}>{item.label}</a>
    {/each}
  </nav>
</header>

<main id="main-content" class:wide={screen === 'apps' || screen === 'releases'}>
  <header class="page-head">
    {#if screen === 'register'}<a class="back" href="#/apps">← Apps</a>{/if}
    {#if screen === 'detail'}<a class="back" href="#/releases">← Histórico de releases</a>{/if}
    <h1 bind:this={heading} tabindex="-1">{titles[screen]}</h1>
    {#if screen === 'apps'}<p>Veja quais apps podem receber atualizações OTA.</p>{/if}
    {#if screen === 'register'}<p>Defina as plataformas e os canais que este app poderá usar.</p>{/if}
    {#if screen === 'publish'}<p>Envie o bundle de um app. Mudanças nativas exigem um novo build na loja.</p>{/if}
    {#if screen === 'releases'}<p>Consulte as versões publicadas por app, plataforma e canal.</p>{/if}
    {#if screen === 'access'}<p>Entre com uma das opções habilitadas, ou use um token de serviço.</p>{/if}
  </header>

  {#if status}<p class="feedback" role={status.kind === 'error' ? 'alert' : 'status'} data-kind={status.kind}>{status.text}</p>{/if}
  {#if loadError && screen !== 'access'}
    <div class="feedback" data-kind="error">
      <p role="alert">{loadError}</p>
      <div class="actions">
        <a href="#/access" class="button secondary">Configurar acesso</a>
        <button type="button" class="secondary" disabled={loading} onclick={() => void load()}>Tentar novamente</button>
      </div>
    </div>
  {/if}

  {#if screen === 'apps'}
    {#if loading && apps.length === 0}<p role="status">Carregando apps…</p>
    {:else if !loadError || apps.length > 0}
      {#if apps.length === 0}
        <section class="empty"><h2>Nenhum app cadastrado</h2><p>Cadastre o primeiro app para poder publicar uma release.</p><a class="button" href="#/apps/new">Cadastrar app</a></section>
      {:else}
        <div class="list-head"><p>{apps.length} {apps.length === 1 ? 'app cadastrado' : 'apps cadastrados'}</p><a class="button" href="#/apps/new">Cadastrar app</a></div>
        <ul class="records">
          {#each apps as app (app.slug)}
            <li class="app-record"><div><h2>{app.name}</h2><code>{app.slug}</code></div><div><span class="caption">Plataformas</span>{app.platforms.map(platform => platform === 'ios' ? 'iOS' : 'Android').join(', ') || '—'}</div><div><span class="caption">Canais</span>{app.channels.join(', ') || '—'}</div><a href={`#/publish?app=${encodeURIComponent(app.slug)}`} aria-label={`Publicar release para ${app.name}`}>Publicar release <span aria-hidden="true">→</span></a></li>
          {/each}
        </ul>
      {/if}
    {/if}
  {:else if screen === 'register'}
    <form class="form" onsubmit={createApp} novalidate>
      <label for="app-name">Nome</label>
      <input id="app-name" bind:value={register.name} aria-invalid={Boolean(registerErrors.name)} aria-describedby={registerErrors.name ? 'app-name-err' : undefined}/>
      {#if registerErrors.name}<p class="field-error" id="app-name-err">{registerErrors.name}</p>{/if}
      <label for="app-slug">Slug <span class="caption">opcional</span></label>
      <input id="app-slug" bind:value={register.slug} spellcheck="false" aria-invalid={Boolean(registerErrors.slug)} aria-describedby="app-slug-help" />
      <p id="app-slug-help" class={registerErrors.slug ? 'field-error' : 'helper'}>{registerErrors.slug ?? 'Se ficar vazio, o painel gera o slug a partir do nome.'}</p>
      <fieldset><legend>Plataformas</legend><div class="actions">
        <label class="check"><input type="checkbox" value="ios" bind:group={register.platforms} aria-invalid={Boolean(registerErrors.platforms)} aria-describedby={registerErrors.platforms ? 'platform-err' : undefined}/> iOS</label>
        <label class="check"><input type="checkbox" value="android" bind:group={register.platforms} aria-invalid={Boolean(registerErrors.platforms)} aria-describedby={registerErrors.platforms ? 'platform-err' : undefined}/> Android</label>
      </div>{#if registerErrors.platforms}<p class="field-error" id="platform-err">{registerErrors.platforms}</p>{/if}</fieldset>
      <label for="app-channels">Canais</label>
      <input id="app-channels" bind:value={register.channels} spellcheck="false" aria-invalid={Boolean(registerErrors.channels)} aria-describedby="channels-help"/>
      <p id="channels-help" class={registerErrors.channels ? 'field-error' : 'helper'}>{registerErrors.channels ?? 'Separe os canais por vírgulas, por exemplo: stable, beta.'}</p>
      <div class="actions form-actions"><button disabled={busy || loading || Boolean(loadError)}>{busy ? 'Cadastrando…' : 'Cadastrar app'}</button><a href="#/apps" class="button secondary">Voltar aos apps</a></div>
    </form>
  {:else if screen === 'publish'}
    {#if loading && apps.length === 0}<p role="status">Carregando apps…</p>
    {:else if apps.length === 0 && !loadError}<section class="empty"><h2>Cadastre um app primeiro</h2><p>A release precisa de um app, uma plataforma e um canal cadastrados.</p><a class="button" href="#/apps/new">Cadastrar app</a></section>
    {:else if apps.length > 0}
      <form class="form" onsubmit={publish} novalidate>
        <div class="fields three">
          <div class="field"><label for="publish-app">App</label><select id="publish-app" bind:value={form.app} onchange={event => pickApp(event.currentTarget.value)} aria-invalid={Boolean(errors.app)} aria-describedby={errors.app ? 'publish-app-error' : undefined}>{#each apps as app (app.slug)}<option value={app.slug}>{app.name}</option>{/each}</select>{#if errors.app}<span id="publish-app-error" class="field-error">{errors.app}</span>{/if}</div>
          <div class="field"><label for="publish-platform">Plataforma</label><select id="publish-platform" bind:value={form.platform} aria-invalid={Boolean(errors.platform)} aria-describedby={errors.platform ? 'publish-platform-error' : undefined}>{#each platforms as platform}<option value={platform}>{platform === 'ios' ? 'iOS' : 'Android'}</option>{/each}</select>{#if errors.platform}<span id="publish-platform-error" class="field-error">{errors.platform}</span>{/if}</div>
          <div class="field"><label for="publish-channel">Canal</label><select id="publish-channel" bind:value={form.channel} aria-invalid={Boolean(errors.channel)} aria-describedby={errors.channel ? 'publish-channel-error' : undefined}>{#each channels as channel}<option value={channel}>{channel}</option>{/each}</select>{#if errors.channel}<span id="publish-channel-error" class="field-error">{errors.channel}</span>{/if}</div>
        </div>
        <div class="fields">
          <div class="field"><label for="publish-version">Versão</label><input id="publish-version" bind:value={form.version} placeholder="1.2.0" spellcheck="false" aria-invalid={Boolean(errors.version)} aria-describedby={errors.version ? 'publish-version-error' : undefined}/>{#if errors.version}<span id="publish-version-error" class="field-error">{errors.version}</span>{/if}</div>
          <div class="field"><label for="publish-minNative">Build nativo mínimo</label><input id="publish-minNative" type="number" min="0" bind:value={form.minNative} aria-invalid={Boolean(errors.minNative)} aria-describedby={errors.minNative ? 'publish-minNative-error' : undefined}/>{#if errors.minNative}<span id="publish-minNative-error" class="field-error">{errors.minNative}</span>{/if}</div>
        </div>
        <label for="bundle">Bundle</label>
        <input id="bundle" type="file" accept=".hbc,.js" aria-invalid={Boolean(errors.file)} aria-describedby="bundle-help" onchange={event => file = event.currentTarget.files?.[0] ?? null}/>
        <p id="bundle-help" class={errors.file ? 'field-error' : 'helper'}>{errors.file ?? (file ? `Selecionado: ${file.name}` : 'Escolha o main.hbc gerado pelo nitro-ui bundle.')}</p>
        <label for="release-notes">Notas <span class="caption">opcional</span></label>
        <textarea id="release-notes" rows="3" bind:value={form.notes}></textarea>
        <label class="check"><input type="checkbox" bind:checked={form.mandatory}/> Atualização obrigatória</label>
        {#if manifestUrl}<details class="manifest"><summary>URL de exemplo do manifesto</summary><code>{manifestUrl}</code></details>{/if}
        <div class="actions form-actions"><button disabled={busy || loading || Boolean(loadError)}>{busy ? 'Publicando…' : 'Publicar release'}</button></div>
      </form>
    {/if}
  {:else if screen === 'releases'}
    {#if loading && releases.length === 0}<p role="status">Carregando releases…</p>
    {:else if !loadError || releases.length > 0}
      {#if releases.length === 0}<section class="empty"><h2>Nenhuma release publicada</h2><p>As versões publicadas aparecem aqui.</p><a class="button" href="#/publish">Publicar release</a></section>
      {:else}
        <div class="list-head"><label class="filter">App <select bind:value={releaseFilter}><option value="">Todos os apps</option>{#each apps as app (app.slug)}<option value={app.slug}>{app.name}</option>{/each}</select></label><a class="button" href="#/publish">Publicar release</a></div>
        <ul class="records">
          {#each visibleReleases as release (release.id)}
            <li class="release-record"><div><h2>{release.app} <span class="version">{release.version}</span></h2><span class="caption">{release.mandatory ? 'Obrigatória' : 'Opcional'}</span></div><div>{release.platform === 'ios' ? 'iOS' : 'Android'} · {release.channel}</div><time datetime={release.publishedAt}>{date.format(new Date(release.publishedAt))}</time><a href={`#/releases/${release.id}`} aria-label={`Ver detalhes de ${release.app} ${release.version} ${release.platform} ${release.channel}`}>Ver detalhes <span aria-hidden="true">→</span></a></li>
          {:else}<li class="empty">Nenhuma release para este app. <button type="button" class="secondary" onclick={() => releaseFilter = ''}>Limpar filtro</button></li>{/each}
        </ul>
      {/if}
    {/if}
  {:else if screen === 'detail'}
    {#if currentRelease}
      <section class="record-detail"><h2>{currentRelease.app} <span class="version">{currentRelease.version}</span></h2>
        <dl><div><dt>Plataforma</dt><dd>{currentRelease.platform === 'ios' ? 'iOS' : 'Android'}</dd></div><div><dt>Canal</dt><dd>{currentRelease.channel}</dd></div><div><dt>Publicada em</dt><dd>{date.format(new Date(currentRelease.publishedAt))}</dd></div><div><dt>Publicada por</dt><dd>{currentRelease.publishedBy ?? '—'}</dd></div><div><dt>Build nativo mínimo</dt><dd>{currentRelease.minNative}</dd></div><div><dt>Tamanho</dt><dd>{number.format(currentRelease.size)} bytes</dd></div><div><dt>Atualização</dt><dd>{currentRelease.mandatory ? 'Obrigatória' : 'Opcional'}</dd></div></dl>
        <h3>Notas</h3><p class="notes">{currentRelease.notes || 'Sem notas.'}</p>
        <h3>SHA-256 do bundle</h3><code>{currentRelease.sha256}</code><p><a href={currentRelease.url} target="_blank" rel="noreferrer">Abrir bundle (nova aba)</a></p>
      </section>
      <section class="danger" aria-labelledby="remove-title"><h2 id="remove-title">Remover release</h2>
        <p>O manifesto deixará de oferecer esta versão. Se existir uma versão anterior compatível, ela poderá voltar a ser oferecida.</p>
        {#if confirming}
          <p><strong>Confirma remover {currentRelease.app} {currentRelease.version} ({currentRelease.platform} / {currentRelease.channel})?</strong></p>
          <div class="actions"><button class="secondary" bind:this={confirmButton} disabled={busy} onclick={async () => { confirming = false; await tick(); removeTrigger?.focus() }}>Cancelar</button><button disabled={busy || loading || Boolean(loadError)} onclick={() => { if (currentRelease) void remove(currentRelease) }}>{busy ? 'Removendo…' : 'Confirmar remoção'}</button></div>
        {:else}<button class="secondary danger-button" bind:this={removeTrigger} disabled={busy || Boolean(loadError)} onclick={async () => { confirming = true; await tick(); confirmButton?.focus() }}>Remover release</button>{/if}
      </section>
    {:else if loading}<p role="status">Carregando release…</p>
    {:else if !loadError}<p>Esta release não foi encontrada. <a href="#/releases">Voltar ao histórico</a></p>{/if}
  {:else if screen === 'adoption'}
    {#if apps.length === 0}
      <section class="empty"><h2>Nenhum app cadastrado</h2><p>Cadastre um app para ver os lançamentos por versão.</p><a class="button" href="#/apps/new">Cadastrar app</a></section>
    {:else}
      <div class="list-head">
        <label class="filter">App
          <select value={adoptionApp} onchange={(event) => void loadAdoption(event.currentTarget.value)}>
            {#each apps as app (app.slug)}<option value={app.slug}>{app.name}</option>{/each}
          </select>
        </label>
        {#if adoption}<p>{number.format(adoption.launches)} lançamentos</p>{/if}
      </div>
      {#if adoptionError}<p class="err" role="alert">{adoptionError}</p>{/if}
      {#if adoption && adoption.versions.length === 0}
        <section class="empty"><h2>Sem lançamentos ainda</h2><p>O app reporta um lançamento a cada abertura; os números aparecem aqui.</p></section>
      {:else if adoption}
        <ul class="records">
          {#each adoption.versions as row (`${row.platform}-${row.version}`)}
            <li class="release-record">
              <div><h2><span class="version">{row.version}</span></h2><span class="caption">{row.platform === 'ios' ? 'iOS' : 'Android'}</span></div>
              <div>{number.format(row.hits)} {row.hits === 1 ? 'lançamento' : 'lançamentos'}</div>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  {:else if screen === 'access'}
    {#if identity?.mode === 'session'}
      <section class="empty"><h2>Acesso ativo</h2><p>Você está como <strong>{identity.email}</strong> ({identity.provider}).</p><a class="button" href="#/apps">Ir para os apps</a></section>
    {:else}
      <section class="form">
        <h2>Entrar</h2>
        {#if authLoading}
          <p role="status">Carregando opções de entrada…</p>
        {:else if authError}
          <p class="field-error" role="alert">Não foi possível carregar as opções de entrada.</p>
          <div class="actions form-actions"><button type="button" class="secondary" onclick={() => void loadAuth()}>Tentar novamente</button></div>
        {:else}
          {#if authOptions?.muira}
            <a class="button" href="/auth/muira/redirect">Entrar com Muira</a>
          {/if}
          {#each authOptions?.social ?? [] as provider (provider)}
            <a class="button" href={`/auth/${provider}/redirect`}>Continuar com {provider === 'google' ? 'Google' : 'GitHub'}</a>
          {/each}
          {#if authOptions?.magic}
            <form onsubmit={requestMagic}>
              <label for="magic-email">Link por e-mail</label>
              <input id="magic-email" type="email" autocomplete="email" required bind:value={magicEmail} />
              <div class="actions form-actions"><button disabled={busy}>Enviar link</button></div>
            </form>
            {#if magicSent}<p role="status">Se o e-mail estiver autorizado, o link chega em instantes.</p>{/if}
          {/if}
          {#if authOptions && !authOptions.muira && (authOptions.social?.length ?? 0) === 0 && !authOptions.magic}
            <p>Nenhum login configurado. Use um token de serviço.</p>
          {/if}
        {/if}
      </section>
    {/if}
    <details>
      <summary>Usar um token de serviço</summary>
      <form class="form" onsubmit={saveAccess}>
        <label for="access-token">Token de acesso</label><input id="access-token" type="password" autocomplete="off" spellcheck="false" required bind:value={accessInput} aria-invalid={Boolean(accessError)} aria-describedby={accessError ? 'access-error' : undefined}/>
        {#if accessError}<p class="field-error" id="access-error" role="alert">{accessError}</p>{/if}
        <div class="actions form-actions"><button disabled={loading || busy}>{loading ? 'Validando…' : 'Validar acesso'}</button></div>
      </form>
    </details>
  {:else}<p><a href="#/apps">Voltar aos apps</a></p>{/if}
</main>
