<script lang="ts">
  import { onDestroy, untrack } from 'svelte'
  import { ApiError, resource, type Task } from '$lib/api'
  import { Button, Checkbox, EmptyState, ErrorPanel, HelpButton, Section, t } from '$lib/kit'
  import Measure from '$lib/collision/Measure.svelte'
  import { isOf, run, useModels } from '../ui/shared.svelte'
  import type { Counts, Make, Overview } from '../../../bindings/ed-model/grass'
  const { api, view } = useModels()
  const l = (key: string, ...values: unknown[]) => t('MODEL_GrassBuilder_' + key, ...values)
  const tip = (key: string, ...values: unknown[]) => l(key + '_TT', ...values)
  const subject = resource(
    async () => {
      const index = view.view
      const value = await api.call('model/view/state', { view: index })
      return { index, value }
    },
    {
      outdated: (event) => isOf(event, api.id, view.view) || (event.kind === 'doc-changed' && event.project === api.id),
    },
  )
  const current = $derived(subject.value?.index === view.view ? subject.value.value : undefined)
  const model = $derived(current?.loading ? undefined : current?.model?.model)
  let angle = $state(180)
  let densities = $state<Make['densities']>([1, 0, 0, 0, 0, 0])
  let selection = $state.raw<{ id: number; objects: number[] }>()
  let data = $state.raw<Overview>()
  let reading = $state(false)
  let error = $state.raw<ApiError>()
  let result = $state('')
  let task = $state.raw<Task<Counts>>()
  const page = $derived(data?.id === model ? data : undefined)
  const meshes = $derived(page?.meshes ?? [])
  const objects = $derived(selection && selection.id === page?.id ? selection.objects : meshes.map((m) => m.object))
  const chosen = $derived(meshes.filter((m) => objects.includes(m.object)))
  const kept = $derived(chosen.reduce((n, m) => n + m.kept, 0))
  const total = $derived(chosen.reduce((n, m) => n + m.total, 0))
  const any = $derived(densities.some((d) => d > 0))
  const disabled = $derived(!any || !kept || reading || !!task || !page || page.angle !== angle)
  const action = $derived(page?.existing ? 'Rebuild' : 'Build')
  let show = $state(true)

  $effect(() => {
    const index = view.view,
      id = model,
      slope = angle
    // The editor can change meshes or sidecars while the same model stays open.
    void current
    if (id === undefined) {
      data = undefined
      reading = false
      return
    }
    reading = true
    error = undefined
    let stale = false
    let stop: (() => Promise<void>) | undefined
    const timer = setTimeout(() => {
      const next = api.startTask('model/grass/inspect', { view: index, id, angle: slope })
      stop = next.cancel
      next.done
        .then(
          (value) => {
            if (stale) return
            data = value
            if (selection?.id === value.id) {
              const allowed = new Set(value.meshes.map((m) => m.object))
              selection = { id: value.id, objects: selection.objects.filter((object) => allowed.has(object)) }
            }
          },
          (e) => {
            if (!stale) {
              error = ApiError.from(e)
              data = undefined
            }
          },
        )
        .finally(() => {
          if (!stale) reading = false
        })
    }, 120)
    return () => {
      stale = true
      clearTimeout(timer)
      if (stop) run(stop())
    }
  })

  $effect(() => {
    void model
    untrack(() => {
      result = ''
      selection = undefined
    })
  })
  onDestroy(() => {
    if (task) run(task.cancel())
  })

  function select(objects: number[]) {
    if (page) selection = { id: page.id, objects }
  }
  function toggle(id: number, on: boolean) {
    select(on ? [...objects, id] : objects.filter((object) => object !== id))
  }

  async function build() {
    if (!page || disabled) return
    const before = page
    result = ''
    error = undefined
    const current = api.startTask('model/grass/build', {
      request: { view: view.view, id: before.id, angle },
      version: before.version,
      meshes: chosen.map((m) => m.object),
      densities: $state.snapshot(densities),
    })
    task = current
    try {
      const done = await current.done
      if (model === before.id) result = l('Built_Log', before.name, done.vertices, done.faces, done.volumes)
    } catch (e) {
      const failure = ApiError.from(e)
      if (model === before.id && failure.code !== 'Cancelled') error = failure
    } finally {
      task = undefined
    }
  }
</script>

<div class="grass" aria-busy={reading || !!task}>
  <div class="row"><strong>{l('Header')}</strong><HelpButton title={l('Header')} texts={[l('Hint')]} /></div>
  {#if error || subject.error}<ErrorPanel error={(error ?? subject.error)!} onretry={subject.refresh} />{/if}
  {#if page?.unavailable}<EmptyState title={page.unavailable} />
  {:else if page}
    <Section title={l('File_Header')} tip={tip('File_Header')}>
      {#if page.worldTile}<p class="warning">{l('Open_World_Tile')}</p>{/if}
      {#if page.existing}
        <p>{l('File_Info', page.file, page.existing.vertices, page.existing.faces, page.existing.volumes)}</p>
        {#if page.created}<p>{l('New_File')}</p>{/if}
      {:else}<p>{l('No_File', page.name)}</p>{/if}
    </Section>
    <div class="steps" inert={!!task}>
      <Section title={l('Meshes_Header')} tip={tip('Meshes_Header')} bind:open={show}>
        <p>{l('Meshes_Selected', chosen.length, meshes.length)}</p>
        <div class="row">
          <Button onclick={() => select(meshes.map((m) => m.object))} tip={tip('Select_All')}>{l('Select_All')}</Button>
          <Button onclick={() => select([])} tip={tip('Select_None')}>{l('Select_None')}</Button>
        </div>
        <div class="items">
          {#each meshes as mesh, i (mesh.object)}
            <Checkbox
              checked={objects.includes(mesh.object)}
              onchange={(on) => toggle(mesh.object, on)}
              tip={tip('Mesh_Entry')}
            >
              {l('Mesh_Entry', i, mesh.material, mesh.total)}
            </Checkbox>
          {/each}
        </div>
      </Section>
      <Section title={l('Faces_Header')} tip={tip('Faces_Header')}>
        <div title={tip('Max_Angle')}>
          <Measure
            label={l('Max_Angle_Format').replace('%.0f', angle.toFixed(0))}
            value={angle}
            range={{ min: 0, max: 180, step: 1 }}
            onchange={(value) => (angle = value)}
          />
        </div>
        <p>{reading ? t('KIT_Loading') : l('Faces_Kept', kept, total)}</p>
      </Section>
      <Section title={l('Densities_Header')} tip={tip('Densities_Header')}>
        {#each densities as density, index (index)}
          <div title={tip('Density', index)}>
            <Measure
              label={l('Density_Format', index).replace('%.2f', density.toFixed(2))}
              value={density}
              range={{ min: 0, step: 0.05 }}
              onchange={(value) => (densities[index] = value)}
            />
          </div>
        {/each}
        {#if !any}<p class="warning">{l('No_Density')}</p>{/if}
      </Section>
      <Section title={l('Actions_Header')} tip={tip('Actions_Header')}>
        {#if page.existing && !page.created}<p class="warning">{l('Rebuild_Note')}</p>{/if}
        <Button primary {disabled} onclick={build} tip={tip(action, page.file)}>{l(action)}</Button>
      </Section>
    </div>
    {#if task}
      <Section title={l('Progress_Header')} tip={tip('Progress_Header')}>
        <p role="status">{l('Building')}</p>
        <Button onclick={() => task && run(task.cancel())} tip={tip('Cancel')}>{l('Cancel')}</Button>
      </Section>
    {:else if result}<p role="status">{result}</p>{/if}
  {:else if subject.loading || reading}<p role="status">{t('KIT_Loading')}</p>
  {:else if !error}<EmptyState title={l('No_Model')} />{/if}
</div>

<style>
  .grass,
  .steps,
  .items {
    display: flex;
    flex-direction: column;
    gap: 0.4rem;
    min-width: 0;
  }
  .grass {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 0.5rem;
  }
  .row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .items {
    max-height: 14rem;
    overflow: auto;
  }
  .warning {
    color: var(--kit-warning, var(--ImGui_PlotHistogram));
  }
  p {
    margin: 0;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
</style>
