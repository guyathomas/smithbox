<script lang="ts">
  import { untrack } from 'svelte'
  import { ApiError } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Section, t } from '$lib/kit'
  import Measure from '$lib/collision/Measure.svelte'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { c, tip } from './state.svelte'
  import type { CreationSettings } from './create-settings.svelte'
  import type { Catalog, CreateTarget, CreationShape } from '../../../bindings/ed-maptools/collision'

  const {
    prefs,
    target,
    selection,
    onchange,
  }: {
    prefs: CreationSettings
    target: CreateTarget
    selection: string
    onchange: (shape: CreationShape | undefined) => void
  } = $props()
  const { api } = useMaps()
  const config = $derived(prefs.config)
  let catalog = $state.raw<Catalog>()
  let included = $state.raw<number[][]>([])
  let error = $state.raw<ApiError>()
  let retry = $state(0)
  const first = $derived(catalog?.rows.find((row) => row.meshes.length)?.source)

  $effect(() => {
    void selection
    void retry
    const current = target
    catalog = undefined
    error = undefined
    const job = api.startTask('map/collision/create-sources', current)
    let alive = true
    void job.done.then(
      (result) => {
        if (!alive) return
        catalog = result
        included = result.rows.map((row) => row.meshes.map((_, i) => i))
      },
      (reason) => {
        if (alive) error = ApiError.from(reason)
      },
    )
    return () => {
      alive = false
      run(job.cancel())
    }
  })
  $effect(() => {
    const shape =
      catalog && included.some((list) => list.length)
        ? { kind: 'SelectedFlver' as const, source: catalog.token, included, simplify: prefs.simplify }
        : undefined
    untrack(() => onchange(shape))
  })
  function chooseAll(on: boolean) {
    included = catalog?.rows.map((row) => (on ? row.meshes.map((_, i) => i) : [])) ?? []
  }
  function toggle(part: number, mesh: number, on: boolean) {
    included = included.map((row, i) => (i !== part ? row : on ? [...row, mesh] : row.filter((id) => id !== mesh)))
  }
</script>

{#if error}
  <ErrorPanel {error} onretry={() => retry++} />
{:else if !catalog}
  <p role="status">{t('KIT_Loading')}</p>
{:else if !first}
  <p class="warning">{c('Create_Flver_None_Readable')}</p>
{:else}
  <p>
    {catalog.rows.length === 1
      ? c('Create_Flver_Source', first.name, first.model)
      : c('Create_Flver_Sources', catalog.rows.length, first.name)}
  </p>
  <Section
    title={c('Create_Flver_Meshes_Header')}
    bind:open={
      () => config.MapEditor_CollisionEditor_Show_Flver_Meshes ?? true,
      (open) => prefs.set({ MapEditor_CollisionEditor_Show_Flver_Meshes: open })
    }
  >
    <div class="actions">
      <Button onclick={() => chooseAll(true)}>{c('Create_Flver_All')}</Button>
      <Button onclick={() => chooseAll(false)}>{c('Create_Flver_None')}</Button>
    </div>
    {#if config.MapEditor_CollisionEditor_Show_Flver_Meshes ?? true}
      <div class="meshes">
        {#each catalog.rows as part, pi (part.source.object)}
          {#if part.warning}
            <p class="warning">{part.source.name} — {part.warning}</p>
          {:else}
            <details open={catalog.rows.length === 1}>
              <summary>{part.source.name} · {included[pi]?.length ?? 0}/{part.meshes.length}</summary>
              {#each part.meshes as mesh, mi (mi)}
                <Checkbox
                  checked={included[pi]?.includes(mi) ?? false}
                  onchange={(on) => toggle(pi, mi, on)}
                  tip={c('Create_Preview_Triangles', mesh.triangles)}
                >
                  {c('Create_Flver_Mesh', mi, mesh.material)}{mesh.id === null ? '' : ' (' + mesh.id + ')'}
                </Checkbox>
              {/each}
            </details>
          {/if}
        {/each}
      </div>
    {/if}
  </Section>
  <Section
    title={c('Create_Flver_Simplify_Header')}
    bind:open={
      () => config.MapEditor_CollisionEditor_Show_Flver_Simplify ?? true,
      (open) => prefs.set({ MapEditor_CollisionEditor_Show_Flver_Simplify: open })
    }
  >
    {#if config.MapEditor_CollisionEditor_Show_Flver_Simplify ?? true}
      <Checkbox
        checked={!!prefs.simplify}
        tip={tip('Create_Flver_Simplify')}
        onchange={(on) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify: on })}
      >
        {c('Create_Flver_Simplify')}
      </Checkbox>
      {#if prefs.simplify}
        <Measure
          label={c('Create_Flver_Simplify_Target')}
          value={prefs.simplify.target}
          range={{ min: 1, max: 100, step: 1 }}
          onchange={(target) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify_Target: target })}
        />
        <Measure
          label={c('Create_Flver_Simplify_Max_Error')}
          value={prefs.simplify.error}
          range={{ min: 0.001, step: 0.01 }}
          onchange={(error) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify_Max_Error: error })}
        />
        <Checkbox
          checked={prefs.simplify.locked}
          tip={tip('Create_Flver_Simplify_Lock_Borders')}
          onchange={(locked) => prefs.set({ MapEditor_CollisionEditor_Flver_Simplify_Lock_Borders: locked })}
        >
          {c('Create_Flver_Simplify_Lock_Borders')}
        </Checkbox>
      {/if}
    {/if}
  </Section>
{/if}

<style>
  .meshes {
    display: flex;
    flex-direction: column;
    max-height: 20rem;
    overflow: auto;
    gap: 0.3rem;
    min-width: 0;
  }
  summary {
    cursor: pointer;
  }
  details {
    overflow-wrap: anywhere;
  }
</style>
