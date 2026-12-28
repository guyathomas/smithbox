<script lang="ts">
  import { onDestroy } from 'svelte'
  import { resource, type Task } from '$lib/api'
  import { Button, Dialog, ErrorPanel, Select, t, tooltip } from '$lib/kit'
  import type { AtlasTextures } from '../../../../bindings/ed-map/actions'
  import { run, useMaps } from '../shared.svelte'

  let { part, map, docs }: { part: number; map: string; docs: number[] } = $props()
  const { api, shared } = useMaps()
  const text = (key: string, ...args: unknown[]) => t('MAP_LightAtlas_Add_Entry_' + key, ...args)
  const title = $derived(t('MAP_LightAtlas_Add_Entry'))
  const pair = (values: number[]) => values.map((value) => Number(value.toFixed(3))).join(', ')

  let open = $state(false)
  let chosen = $state<number>()
  let picked = $state.raw<{ file: number; bake: string; model: string; atlas: number; region?: number | null }>()
  function show() {
    chosen = undefined
    picked = undefined
    open = true
  }

  // Refresh from the file list down. Only the displayed map can invalidate these choices.
  const files = resource(async () => (open ? api.call('map/light-atlas/files', { part }) : []), {
    outdated: (event) =>
      open && event.kind === 'doc-changed' && event.project === api.id && event.docs.some((doc) => docs.includes(doc)),
  })
  const list = $derived(files.loading || files.error ? [] : (files.value ?? []))
  const file = $derived(list.find((f) => f.node === chosen) ?? list.find((f) => f.bake === '0000') ?? list[0])
  let task: Task<AtlasTextures> | undefined
  const textures = resource(
    async () => {
      if (task) run(task.cancel())
      if (!open || !file) return
      const node = file.node
      const current = (task = api.startTask('map/light-atlas/textures', { part, file: node }))
      try {
        return { node, ...(await current.done) }
      } finally {
        if (task === current) task = undefined
      }
    },
    { outdated: () => false },
  )
  onDestroy(() => {
    if (task) run(task.cancel())
  })
  const available = $derived(
    !textures.loading && !textures.error && textures.value?.node === file?.node ? textures.value : undefined,
  )
  const previous = $derived(
    picked && picked.file === file?.node && picked.bake === file.bake && picked.model === available?.model
      ? picked
      : undefined,
  )
  const atlas = $derived(previous && available?.ids.includes(previous.atlas) ? previous.atlas : available?.ids[0])
  function pick(id: number, region?: number | null) {
    if (!file || !available) return
    picked = { file: file.node, bake: file.bake, model: available.model, atlas: id, region }
  }
  const regions = resource(
    async () => {
      if (!open || !file || atlas === undefined) return
      const args = { part, file: file.node, atlasId: atlas }
      return { ...args, rows: await api.call('map/light-atlas/regions', args) }
    },
    { outdated: () => false },
  )
  const options = $derived(
    !regions.loading && !regions.error && regions.value?.file === file?.node && regions.value?.atlasId === atlas
      ? regions.value?.rows
      : undefined,
  )
  const source = $derived.by(() => {
    if (previous && previous.atlas === atlas) {
      if (previous.region === null) return null
      const region = options?.find((row) => row.entry === previous.region)
      if (region) return region
    }
    return options?.at(-1) ?? null
  })
  async function apply() {
    if (!file || !available || atlas === undefined || !options) return false
    try {
      const changes = await api.startTask('map/light-atlas/apply', {
        part,
        model: available.model,
        file,
        atlasId: atlas,
        region: source,
      }).done
      const reveal = changes?.reveal
      if (reveal?.editor === 'map' && reveal.objects.length) shared.wanted[reveal.view] = { object: reveal.objects[0]! }
    } catch (error) {
      files.refresh()
      throw error
    }
    return true
  }
</script>

<Button tip={text('TT')} onclick={show}>{title}</Button>
<Dialog
  bind:open
  {title}
  width={32}
  onapply={options ? apply : undefined}
  apply={text('Apply')}
  cancel={text(available && !available.ids.length ? 'Close' : 'Cancel')}
>
  {#if files.error}
    <ErrorPanel error={files.error} onretry={files.refresh} />
  {:else if file}
    <div class="fields">
      {#if list.length > 1}
        <span>{text('File')}</span>
        <Select
          label={text('File')}
          value={String(file.node)}
          options={list.map((item) => ({ label: item.name, value: String(item.node) }))}
          onselect={(value) => {
            chosen = Number(value)
            picked = undefined
          }}
        />
      {/if}
      {#if textures.error}
        <ErrorPanel error={textures.error} onretry={textures.refresh} />
      {:else if !available}
        <p>{text('Reading')}</p>
      {:else if atlas === undefined}
        <p>{text('None', available.model, map, file.bake)}</p>
      {:else}
        <span {@attach tooltip(text('Atlas_TT'))}>{text('Atlas')}</span>
        <Select
          label={text('Atlas')}
          value={String(atlas)}
          options={available.ids.map((id) => ({ label: String(id).padStart(3, '0'), value: String(id) }))}
          onselect={(value) => pick(Number(value))}
        />
        {#if regions.error}
          <ErrorPanel error={regions.error} onretry={regions.refresh} />
        {:else if options}
          <span {@attach tooltip(text('Region_TT'))}>{text('Region')}</span>
          <Select
            label={text('Region')}
            value={String(source?.entry ?? null)}
            options={[
              { label: text('Whole'), value: 'null' },
              ...options.map((row) => ({
                label: text('Region_Of', row.partName, pair(row.offset), pair(row.scale)),
                value: String(row.entry),
              })),
            ]}
            onselect={(value) => pick(atlas, value === 'null' ? null : Number(value))}
          />
        {/if}
        {#if file.hasEntry}<p>{text('Existing', file.name)}</p>{/if}
      {/if}
    </div>
  {:else if files.loading}
    <p>{text('Reading')}</p>
  {/if}
</Dialog>

<style>
  .fields {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
    gap: 0.5em;
  }
  p {
    grid-column: 1 / -1;
    margin: 0;
  }
</style>
