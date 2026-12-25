<!-- The number of a texture, model or animation, with the file that it is (`FxInspector.Resources.cs`). -->
<script lang="ts">
  import { ApiError, platform, type DocId } from '$lib/api'
  import { Button, t, TextField, tooltip } from '$lib/kit'
  import type { FxResourceKind, FxResourceValue } from '../../../bindings/ed-fx/ui_tree'
  import { run, type Effects } from '../ui/shared.svelte'
  import BrowseResource from './BrowseResource.svelte'
  import ImportResource from './ImportResource.svelte'

  interface Props {
    effects: Effects
    doc: DocId
    label: string
    value: number
    resource: FxResourceValue
    onset: (id: number) => Promise<unknown>
  }
  let { effects, doc, label, value, resource, onset }: Props = $props()
  const { api } = $derived(effects)

  let isBrowsing = $state(false)
  /** The file to import. The animation of a model has the number of that, and no field. */
  let file = $state.raw<{ path: string; id: number; free: number; kind: FxResourceKind }>()

  async function commit(text: string) {
    const id = await api.call('fx/resource/id', { text })
    if (id === null) throw new ApiError({ code: 'Invalid', message: t('FX_Inspector_Resource_Invalid'), details: null })
    if (id !== value) await onset(id)
  }
  async function pick(kind: FxResourceKind) {
    const title = t(`FX_Inspector_Resource_Import_${kind}`)
    const extensions = kind === resource.kind ? resource.extensions : ['anibnd', 'dcx']
    const path = await platform.pickFile({ title, filters: [{ name: title, extensions }] })
    if (path === null) return
    const { id, free } = await api.call('fx/resource/suggest', { path })
    file = { path, free, kind, id: kind === resource.kind ? id : value }
  }
</script>

<div class="field">
  <span {@attach tooltip(t('FX_Inspector_Resource_TT'))}>
    <TextField value={String(value)} {label} oncommit={commit} />
  </span>
  {#if value > 0 && resource.file}
    {#if resource.state === 'Missing'}
      <p class="warning">{t('FX_Inspector_Resource_Missing', resource.file)}</p>
    {:else}
      <p>{resource.state === 'Pending' ? t('FX_Inspector_Resource_Pending', resource.file) : resource.file}</p>
    {/if}
  {/if}
  <div class="buttons">
    <Button
      tip={t(`FX_Inspector_Resource_Browse_${resource.kind}_TT`)}
      disabled={!resource.canBrowse}
      onclick={() => (isBrowsing = true)}
    >
      {t('FX_Inspector_Resource_Browse')}
    </Button>
    <Button
      tip={t(`FX_Inspector_Resource_Import_${resource.kind}_TT`)}
      disabled={!resource.canImport}
      onclick={() => run(pick(resource.kind))}
    >
      {t('FX_Inspector_Resource_Import')}
    </Button>
    {#if resource.hasAnimation}
      <Button
        tip={t('FX_Inspector_Resource_Import_Model_Animation_TT')}
        disabled={!resource.canImport || value <= 0}
        onclick={() => run(pick('Animation'))}
      >
        {t('FX_Inspector_Resource_Import_Model_Animation')}
      </Button>
    {/if}
  </div>
</div>

{#if isBrowsing}
  <BrowseResource {effects} {doc} {resource} current={value} onpick={onset} onclose={() => (isBrowsing = false)} />
{/if}
{#if file}
  <ImportResource
    {effects}
    {doc}
    {file}
    textureType={file.kind === 'Texture' ? resource.textureType : null}
    current={value}
    onimported={async (id) => {
      if (file?.kind === resource.kind && id !== value) await onset(id)
    }}
    onclose={() => (file = undefined)}
  />
{/if}

<style>
  .field {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem;
  }

  p {
    margin: 0;
    color: var(--kit-muted);
    font-size: var(--kit-small);
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--kit-warning);
  }
</style>
