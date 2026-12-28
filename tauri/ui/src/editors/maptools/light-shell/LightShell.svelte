<script lang="ts">
  import { ApiError, resource } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, Section, TextField, t } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import { isOf, useMaps } from '../../map/ui/shared.svelte'
  import PointShape from '../point-shape/PointShape.svelte'
  import type { ShellResult, Texture } from '../../../bindings/ed-maptools/light-shell'

  const { api, view, shared } = useMaps()
  const l = (key: string, ...params: unknown[]) => t('MAP_LightShell_' + key, ...params)

  let busy = $state(false)
  let version = $state<number>()
  let typed = $state.raw<{ map: number; value: string }>()
  let result = $state.raw<{ map: number; area: string; shell: ShellResult }>()
  let error = $state.raw<ApiError>()
  const settings = settingsOf(['MapEditor_LightShell_Help_Seen'])
  const help = $derived(settings.values.MapEditor_LightShell_Help_Seen ?? false)
  const created = $derived(
    result && {
      view: view.view,
      map: result.map,
      model: result.shell.model,
      object: result.shell.object,
    },
  )
  const page = resource(
    async () => {
      const token = created ?? null
      return { token, data: await api.call('map/light-shell/page', { view: view.view, created: token }) }
    },
    { outdated: (event) => isOf(event, api.id, view.view) },
  )
  const active = $derived(page.value?.data.active)
  const id = $derived(active?.id)
  const part = $derived(page.value?.token === created ? active?.part : undefined)
  const target = $derived(
    id === undefined
      ? undefined
      : {
          map: id,
          view: view.view,
          number: typed && typed.map === id ? typed.value : null,
        },
  )
  const options = resource(async () => {
    const current = target
    if (!current) return
    return { current, choice: await api.call('map/light-shell/options', current) }
  })
  const choice = $derived(options.value?.current === target ? options.value?.choice : undefined)
  const number = $derived(target?.number ?? choice?.number ?? '')
  const canCreate = $derived(!busy && version !== undefined && !!choice?.template && !!choice.stem && !choice.used)

  function texture(status: Texture, area: string) {
    if (status === 'NoBinders') return l('Texture_No_Binders', area)
    if (status === 'NoPattern') return l('Texture_No_Pattern', area)
    if (status === 'Kept') return ''
    if ('Added' in status) return l('Texture_Added', status.Added.name, status.Added.path)
    if ('Existing' in status) return l('Texture_Existing', status.Existing)
    return l('Texture_Save_Failed', status.NotSaved.path) + ' ' + status.NotSaved.reason
  }

  async function create() {
    if (!canCreate || !target || !choice?.stem || version === undefined) return
    const args = { target: { ...target, number }, stem: choice.stem, version }
    const area = choice.asset_map.slice(0, 3)
    error = undefined
    busy = true
    try {
      const shell = await api.startTask('map/light-shell/create', args).done
      result = { shell, map: args.target.map, area }
      if (typed?.map === args.target.map) typed = undefined
    } catch (reason) {
      error = ApiError.from(reason)
    } finally {
      options.refresh()
      busy = false
    }
  }

  async function select() {
    const made = created
    if (!part || !made) return
    try {
      await api.call('map/light-shell/select', made)
      shared.wanted[made.view] = { object: made.object }
    } catch (reason) {
      error = ApiError.from(reason)
      page.refresh()
    }
  }
</script>

<div class="shell" aria-busy={busy}>
  <p>{l('Description')}</p>
  <Section
    title={l('Help_Header')}
    tip={l('Help_Header_TT')}
    bind:open={() => help, (open) => settings.set({ MapEditor_LightShell_Help_Seen: !!open })}
  >
    {#if help}<p class="help">{l('Help')}</p>{/if}
  </Section>
  {#if page.error}
    <ErrorPanel error={page.error} onretry={page.refresh} />
  {:else if page.value && !active}
    <EmptyState title={l('No_Map')} />
  {:else if active}
    <Section title={l('Map_Header')}>
      <strong>{active.name}</strong>
      {#if active.alias}<span> {active.alias}</span>{/if}
    </Section>
    <Section title={l('Shape_Header')}>
      <PointShape owner="LightShell" onchange={(id, valid) => (version = valid ? id : undefined)} />
    </Section>
    <Section title={l('Model_Header')}>
      <div class="model">
        <span>{l('Model_Header')}</span>
        <TextField
          label={l('Model_Header')}
          title={l('Number_TT', choice?.digits ?? 6)}
          value={number}
          target={active.id}
          maxlength={choice?.digits}
          disabled={busy}
          oncommit={(value, map) => (typed = { map, value })}
        />
      </div>
      {#if options.error}
        <ErrorPanel error={options.error} onretry={options.refresh} />
      {:else if choice}
        {#if !choice.stem}
          <p class="warning">{l('Invalid_Number', choice.digits)}</p>
        {:else if choice.used}
          <p class="warning">{l('Number_Used', choice.stem)}</p>
        {:else}
          <p>{l('Model_File', choice.stem)}</p>
        {/if}
        {#if !choice.template}
          <p class="warning">{l('Error_No_Template', choice.asset_map)}</p>
        {:else}
          <p>
            {choice.template.vanilla
              ? l('Template_Vanilla', choice.template.stem)
              : l('Template_Map', choice.asset_map)}
          </p>
          <p>{choice.texture ? l('Texture_Made', choice.texture) : l('Texture_Kept')}</p>
        {/if}
      {/if}
    </Section>
    <Button primary disabled={!canCreate} tip={l('Create_TT')} onclick={create}>
      {l(busy ? 'Creating' : 'Create')}
    </Button>
  {/if}
  {#if error}<ErrorPanel {error} />{/if}
  {#if result}
    <p class="saved" role="status">{l('Created', result.shell.path, result.shell.template.stem)}</p>
    <p>{texture(result.shell.texture, result.area)}</p>
    {#if part}<Button tip={l('Select_TT')} onclick={select}>{l('Select', part)}</Button>{/if}
  {/if}
</div>

<style>
  .shell {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0.5rem;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0.35rem 0;
  }
  .help {
    white-space: pre-line;
  }
  .model {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.5rem;
  }
  .warning,
  .shell :global(.warning) {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  .saved {
    color: var(--kit-accent);
  }
</style>
