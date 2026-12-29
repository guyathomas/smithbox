<script lang="ts">
  import { untrack } from 'svelte'
  import { ApiError, type Task } from '$lib/api'
  import { Button, confirm, ErrorPanel, Section, t } from '$lib/kit'
  import { run, useMaps } from '../../map/ui/shared.svelte'
  import { c, tip } from './state.svelte'
  import type { CreationSettings } from './create-settings.svelte'
  import type { CreatePreview, PreviewRequest } from '../../../bindings/ed-maptools/collision'

  const {
    prefs,
    request,
    submit,
    version,
  }: {
    prefs: CreationSettings
    request: PreviewRequest | undefined
    submit: (plan: CreatePreview) => Promise<void>
    version: number
  } = $props()
  const { api } = useMaps()
  const shown = $derived(prefs.config.MapEditor_CollisionEditor_Show_Create_Preview ?? true)
  const key = $derived(request && JSON.stringify([version, request]))
  let retry = $state(0)
  let result = $state.raw<{ key: string; plan: CreatePreview }>()
  let failure = $state.raw<ApiError>()
  let pictureError = $state.raw<ApiError>()
  let url = $state<string>()
  const plan = $derived(result?.key === key ? result?.plan : undefined)

  $effect(() => {
    const stamp = key
    void retry
    result = undefined
    failure = undefined
    if (!stamp) return
    const args = untrack(() => request)
    if (!args) return
    let alive = true
    let task: Task<CreatePreview> | undefined
    const timeout = setTimeout(() => {
      task = api.startTask('map/collision/create-preview', args)
      void task.done.then(
        (plan) => {
          if (alive) result = { key: stamp, plan }
        },
        (reason) => {
          if (alive) failure = ApiError.from(reason)
        },
      )
    }, 100)
    return () => {
      alive = false
      clearTimeout(timeout)
      if (task) run(task.cancel())
    }
  })
  $effect(() => {
    const token = plan?.token
    url = undefined
    pictureError = undefined
    if (!shown || !token) return
    const task = api.startTask('map/collision/create-thumbnail', { view: untrack(() => request!.target.view), token })
    let alive = true
    let image: string | undefined
    void task.done.then(
      (bytes) => {
        if (!alive) return
        image = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }))
        url = image
      },
      (reason) => {
        if (alive) pictureError = ApiError.from(reason)
      },
    )
    return () => {
      alive = false
      run(task.cancel())
      if (image) URL.revokeObjectURL(image)
    }
  })
  async function apply() {
    const current = plan
    if (!current || !request) return
    if (current.overwrite) {
      const files = current.files.map((f) =>
        c(
          !f.exists
            ? 'Create_Overwrite_File_Created'
            : f.layer === 'FallProtection'
              ? 'Create_Overwrite_Fall_Replaced'
              : 'Create_Overwrite_File_Replaced',
          f.name,
        ),
      )
      const text = [
        c('Create_Overwrite_Text', current.model),
        ...files,
        c(current.parts ? 'Create_Overwrite_Parts_Kept' : 'Create_Overwrite_Part_Added', current.parts),
        c('Create_Undo'),
      ].join('\n\n')
      const yes = await confirm({
        title: c('Create_Overwrite_Title'),
        text,
        accept: c('Create_Overwrite_Confirm'),
        cancel: c('Create_Overwrite_Cancel'),
        danger: true,
      })
      if (!yes || current.token !== plan?.token) return
    }
    await submit(current)
  }
</script>

{#if failure}<ErrorPanel error={failure} onretry={() => retry++} />{/if}
{#if key && !plan && !failure}<p role="status">{t('KIT_Loading')}</p>{/if}
{#if plan?.overwrite}<p class="warning">{c('Create_Model_Used', request?.number)}</p>{/if}
<Section title={plan?.overwrite ? c('Create_Overwrite_Header', plan.model) : c('Create_Actions_Header')}>
  <Button
    disabled={!plan}
    primary={!plan?.overwrite}
    tip={tip(plan?.overwrite ? 'Create_Overwrite_Action' : 'Create_Action')}
    onclick={apply}
  >
    {c(plan?.overwrite ? 'Create_Overwrite_Action' : 'Create_Action')}
  </Button>
</Section>
{#if plan}
  <Section
    title={c('Create_Preview_Header')}
    bind:open={() => shown, (open) => prefs.set({ MapEditor_CollisionEditor_Show_Create_Preview: open })}
  >
    {#if prefs.simplify && request?.shape.kind === 'SelectedFlver'}
      <p>
        {c(
          'Create_Flver_Simplify_Result',
          plan.before,
          plan.triangles,
          Math.round((100 * plan.triangles) / plan.before),
        )}
      </p>
    {:else}
      <p>{c('Create_Preview_Triangles', plan.triangles)}</p>
    {/if}
    {#if shown}
      {#if url}<img src={url} alt={c('Create_Preview_Header')} />
      {:else if pictureError}<ErrorPanel error={pictureError} onretry={() => retry++} />
      {:else}<p role="status">{t('KIT_Loading')}</p>{/if}
    {/if}
  </Section>
{/if}

<style>
  img {
    display: block;
    max-width: min(100%, 20rem);
    height: auto;
    margin-inline: auto;
  }
</style>
