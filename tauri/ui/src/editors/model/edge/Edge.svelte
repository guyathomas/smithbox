<script lang="ts">
  import { tick } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, EmptyState, ErrorPanel, HelpButton, NumberField, Section, t } from '$lib/kit'
  import { liveSettings } from '$lib/settings'
  import type { Action, Mode, Stamp } from '../../../bindings/ed-model/edge'
  import { useModels, run, isOf } from '../ui/shared.svelte'
  import { checked, l, hint, type Point } from '$lib/edges/shared'
  import Display from '$lib/edges/Display.svelte'
  import Entries from '$lib/edges/Entries.svelte'
  const { api, view } = useModels()
  const model = (name: string, ...args: unknown[]) => t('MODEL_EdgeEditor_' + name, ...args)
  const settings = liveSettings()
  const source = resource(
    async () => {
      const index = view.view
      const active = await api.call('model/view/state', { view: index })
      if (active.loading || !active.model) return null
      return api.call('model/edge/page', { view: index, id: active.model.model })
    },
    {
      outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const hover = resource(() => api.call('model/edge/hover', { view: view.view }))
  const page = $derived(source.value?.stamp.view === view.view ? source.value : undefined)
  const mode = $derived(page?.mode ?? 'Off')
  const hit = $derived(hover.value)
  const modes: Mode[] = ['Select', 'AddGrapple', 'DrawHang', 'DrawHug', 'Off']
  const drawing = $derived(mode === 'DrawHang' || mode === 'DrawHug')
  const grapples = $derived(page?.entries.filter((row) => row.kind === 'Grapple').length ?? 0)
  const chains = $derived(
    new Set(page?.entries.filter((row) => row.kind !== 'Grapple').map((row) => row.kind + '/' + row.group)).size,
  )
  let position = $state<Point>([0, 0, 0])
  let editing = $state(false)
  // The old page stays visible during refresh, but its stamp no longer describes the selection.
  const busy = $derived(editing || source.loading)
  $effect(() => {
    const index = view.view
    return () => {
      void api.call('model/edge/hide', { view: index }).catch(() => {})
    }
  })
  $effect(() => {
    if (mode === 'Off') return
    const timer = setInterval(hover.refresh, 200)
    return () => clearInterval(timer)
  })

  async function edit(action: Action, stamp: Stamp | undefined = page?.stamp) {
    if (!stamp || editing) return
    editing = true
    try {
      if ((action.kind === 'Mode' && action.mode !== 'Off') || action.kind === 'Frame') {
        await settings.change({ ModelEditor_DisplayEdgePoints: true })
      }
      await api.call('model/edge/action', { stamp, action })
    } finally {
      source.refresh()
      // Wait for the refresh effect to take over before unlocking the controls.
      await tick()
      editing = false
    }
  }
</script>

<div class="row">
  <strong>{model('Header')}</strong><HelpButton title={model('Header')} texts={[model('Hint')]} />
</div>
<Display model />
{#if source.error}
  <ErrorPanel error={source.error} onretry={source.refresh} />
{:else if page}
  <Section title={model('File_Header')} tip={model('File_Header_TT')}>
    {#if page.id === null}
      <p>{model(page.editable ? 'No_File' : 'Not_Object', page.name)}</p>
      {#if page.editable}
        <Button
          disabled={busy || !page.file}
          tip={model('Create_File_TT')}
          onclick={() => run(edit({ kind: 'Create' }))}
        >
          {l('Create_File')}
        </Button>
      {/if}
    {:else}
      {#if page.collision}<p>{model('Map_File', page.collision)}</p>
      {:else}<p>{model('File_Info', page.file, page.id)}</p>{/if}
      {#if !page.editable}<p>{model('Read_Only')}</p>{/if}
      {#if page.created}<p>{model('New_File')}</p>{/if}
      <p>{l('File_Info', page.entries.length, chains, grapples)}</p>
    {/if}
  </Section>
  {#if page.editable}
    <Section title={l('Viewport_Header')} tip={model('Editing_TT')}>
      <div class="row">
        {#each modes as item (item)}
          <Button
            primary={mode === item}
            aria-pressed={mode === item}
            disabled={busy || mode === item}
            tip={item !== 'Off' ? model('Mode_' + item + '_TT') : undefined}
            onclick={() => run(edit({ kind: 'Mode', mode: item }))}
          >
            {item === 'Off' ? l('Stop_Editing') : l('Mode_' + item)}
          </Button>
        {/each}
      </div>
      {#if mode !== 'Off'}
        <p>{model('Mode_' + mode + '_TT')}</p>
        {#if mode === 'Select'}
          <p>{hit?.entry != null ? l('Entry_Header', hit.entry) : l('Hovered_None')}</p>
        {:else}
          <p>{hit?.target ? model('Target') : l('Hovered_None')}</p>
        {/if}
        {#if page.message}<p role="status">{page.message}</p>{/if}
      {/if}
    </Section>
    {#if drawing || mode === 'AddGrapple'}
      <Section title={l('Mode_' + mode)} tip={model('Mode_' + mode + '_TT')}>
        {#if drawing}<p>
            {page.drawing ? l(page.first ? 'Drawing_First' : 'Drawing_Next') : model('Drawing_Start')}
          </p>{/if}
        <p>{hint('Local')}</p>
        <div class="coordinates">
          {#each position as component, axis (axis)}
            <NumberField
              label={hint('Local') + ' ' + 'XYZ'[axis]}
              value={String(component)}
              target={axis}
              oncommit={(text, i) => {
                position[i] = checked(text)
              }}
            />
          {/each}
        </div>
        <div class="row">
          <Button primary disabled={busy} onclick={() => run(edit({ kind: 'Place', position: [...position] }))}>
            {hint('Place')}
          </Button>
          {#if page.drawing}<Button disabled={busy} onclick={() => run(edit({ kind: 'Finish' }))}>
              {l('Finish_Drawing')}
            </Button>{/if}
        </div>
      </Section>
    {/if}
  {/if}
  {#if page.id !== null}
    <fieldset disabled={busy}>
      <Entries {edit} file={page} stamp={page.stamp} readOnly={!page.editable} />
    </fieldset>
    {#if page.editable}<p>{model('Save_Note')}</p>{/if}
  {/if}
{:else}
  <EmptyState title={source.loading ? t('KIT_Loading') : model('No_Model')} />
{/if}

<style>
  fieldset {
    display: contents;
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.35rem;
    margin: 0.4rem 0;
  }
  .coordinates {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.3rem;
  }
  p {
    overflow-wrap: anywhere;
    margin: 0.35rem 0;
  }
</style>
