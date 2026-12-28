<script lang="ts">
  import { onDestroy } from 'svelte'
  import { ApiError, resource, useProject, type Task } from '$lib/api'
  import { Button, Checkbox, Dialog, ErrorPanel, NumberField, t, TextField } from '$lib/kit'
  import { settingsOf } from '$lib/shell'
  import type {
    CharacterScaleModel,
    CharacterScalePreview,
    CharacterScaleRequest,
    CharacterScaleResult,
    Groups,
  } from '../../../bindings/ed-model/character_scale'
  import { run } from '../ui/shared.svelte'
  import { copies } from './copies'
  import Result from './Result.svelte'

  let { open = $bindable(), source, view }: { open: boolean; source: CharacterScaleModel; view: number } = $props()
  const api = useProject()
  const l = (key: string, ...args: unknown[]) => t('CHRSCALE_' + key, ...args)
  const prefs = settingsOf(['ModelEditor_CharacterScale_Last_Scale', 'ModelEditor_CharacterScale_Scale_Mass'])
  const last = $derived(prefs.values.ModelEditor_CharacterScale_Last_Scale ?? 2)
  let entered = $state<string>()
  let scaleMass = $state<boolean>()
  let copy = $state(true)
  let target = $state('')
  const parts = $state({
    models: true,
    skeleton: true,
    clips: true,
    behavior: true,
    timeActs: true,
    ragdoll: true,
    cloth: true,
  })
  const groups: Groups = $state({ body: true, attacks: true, camera: true, spacing: true })
  const mass = $derived(scaleMass ?? prefs.values.ModelEditor_CharacterScale_Scale_Mass ?? true)
  const text = $derived(entered ?? String(last > 0 ? last : 2))
  const scale = $derived(Number(text))
  const problem = $derived(
    !Number.isFinite(scale) || scale <= 0
      ? l('Refuse_Scale_Invalid')
      : Math.abs(scale - 1) < 1e-6
        ? l('Refuse_Scale_One')
        : scale < 0.05 || scale > 20
          ? l('Scale_Extreme')
          : '',
  )
  const request = $derived<CharacterScaleRequest>({
    view,
    doc: source.doc,
    scale,
    scaleMass: mass,
    target: copy ? target.trim() : null,
    ...parts,
    groups: { ...groups },
  })
  const key = $derived(JSON.stringify(request))

  let task: Task<CharacterScalePreview> | undefined
  let running = $state.raw<Task<CharacterScaleResult>>()
  let message = $state('')
  let progress = $state<number | null>(null)
  let result = $state.raw<CharacterScaleResult>()
  let submitted = $state.raw<CharacterScaleRequest>()
  const scan = resource(
    async () => {
      const input = request
      const id = key
      if (task) run(task.cancel())
      if (problem || result) return
      const current = (task = api.startTask('model/character-scale/preview', input))
      try {
        return { id, plan: await current.done }
      } finally {
        if (task === current) task = undefined
      }
    },
    { outdated: () => false },
  )
  onDestroy(() => {
    if (task) run(task.cancel())
  })
  // A scan of the previous choices is still useful for the counts, never for writing.
  const plan = $derived(scan.value?.id === key && !scan.loading && !scan.error ? scan.value.plan : undefined)
  const counts = $derived(scan.value?.plan.contents)
  const rows = $derived(scan.value?.plan.params)
  const copied = $derived(rows && copies(rows))
  const off = $derived(scan.value && !scan.value.plan.hasParams ? l('Part_Body_Params_Off_TT') : false)
  const blocked = $derived(problem || (!plan && (scan.error?.message ?? l('Busy'))) || plan?.refusals[0] || false)
  async function apply() {
    if (!plan || blocked || running) return false
    const input = request
    const token = plan.token
    message = ''
    progress = null
    submitted = input
    prefs.set({
      ModelEditor_CharacterScale_Last_Scale: input.scale,
      ModelEditor_CharacterScale_Scale_Mass: input.scaleMass,
    })
    const current = (running = api.startTask(
      'model/character-scale/apply',
      { request: input, token },
      {
        onprogress: (state) => {
          progress = state.progress
          message = state.message
        },
      },
    ))
    try {
      result = await current.done
    } catch (error) {
      scan.refresh()
      const detail = ApiError.from(error)
      throw new Error(detail.code === 'Cancelled' ? l('Cancelled') : l('Failed', detail.message))
    } finally {
      running = undefined
    }
    return false
  }
</script>

<Dialog
  bind:open
  title={l(result ? 'Result_Title' : running ? 'Progress_Title' : 'Prompt_Title')}
  width={45}
  onapply={result ? undefined : apply}
  {blocked}
  apply={l('Confirm')}
  cancel={l(result ? 'Close' : 'Cancel')}
  danger
>
  {#if running}
    <div class="waiting" role="status">
      <span>{message || l('Progress_Title')}</span>
      <progress max="1" value={progress ?? undefined}></progress>
      <Button onclick={() => running && run(running.cancel())} tip={l('Progress_Cancel_TT')}>
        {l('Progress_Cancel')}
      </Button>
    </div>
  {:else if result && submitted}
    <Result {result} request={submitted} {source} onclose={() => (open = false)} />
  {:else}
    <div class="scale">
      <div class="row">
        <b title={l('Mode_Header_TT')}>{source.character}</b>
        <Button primary={copy} tip={l('Mode_New_Id_TT', source.character)} onclick={() => (copy = true)}>
          {l('Mode_New_Id')}
        </Button>
        <Button primary={!copy} tip={l('Mode_In_Place_TT', source.character)} onclick={() => (copy = false)}>
          {l('Mode_In_Place')}
        </Button>
        {#if copy}
          <div class="input">
            <TextField
              label={l('Mode_New_Id')}
              value={target}
              title={l('New_Id_TT')}
              placeholder={plan?.character ?? 'cNNNN'}
              oncommit={(v) => (target = v.trim())}
            />
          </div>
          <Button tip={l('Suggest_TT')} onclick={() => (target = '')}>{l('Suggest')}</Button>
        {/if}
      </div>
      <div class="row">
        <b title={l('Scale_Header_TT')}>{l('Scale_Header')}</b>
        <div class="input">
          <NumberField
            label={l('Scale_Header')}
            title={l('Scale_TT')}
            value={text}
            oncommit={(v) => (entered = v.trim())}
          />
        </div>
        {#if problem}<span class="alert">{problem}</span>{/if}
      </div>
      <b title={l('Parts_Header_TT')}>{l('Parts_Header')}</b>
      <div class="parts">
        {#snippet part(key: keyof typeof parts, title: string, count?: number)}
          <Checkbox checked={parts[key]} onchange={(v) => (parts[key] = v)} tip={l('Part_' + title + '_TT')}>
            {l('Part_' + title, count ?? '…')}
          </Checkbox>
        {/snippet}
        {@render part('models', 'Models', counts?.models)}
        {@render part('skeleton', 'Skeleton')}
        {@render part('clips', 'Clips', counts?.clips)}
        {@render part('behavior', 'Behavior', counts?.behavior)}
        {@render part('ragdoll', 'Ragdoll', counts?.physics)}
        <Checkbox checked={mass} disabled={!parts.ragdoll} onchange={(v) => (scaleMass = v)} tip={l('Scale_Mass_TT')}>
          {l('Scale_Mass')}
        </Checkbox>
        {@render part('cloth', 'Cloth', counts?.cloth)}
        {@render part('timeActs', 'Time_Acts', counts?.timeActs)}
        {#snippet group(key: keyof Groups, title: string, count?: number, copies?: number)}
          <Checkbox
            checked={groups[key] && !off}
            disabled={off}
            onchange={(v) => (groups[key] = v)}
            tip={off
              ? undefined
              : key === 'attacks'
                ? l('Part_Attacks_TT', rows?.variationForks ?? '…')
                : l('Part_' + title + '_TT')}
          >
            {l('Part_' + title, count ?? '…', copies ?? '…')}
          </Checkbox>
        {/snippet}
        {@render group('body', 'Body_Params', rows?.body)}
        {@render group('spacing', 'Ai_Spacing', rows?.spacing)}
        {@render group('attacks', 'Attacks', rows?.attacks, rows?.attackForks)}
        {@render group('camera', 'Lock_Camera', rows?.cameras, rows?.cameraForks)}
      </div>
      {#if scan.error && !problem}<ErrorPanel error={scan.error} onretry={scan.refresh} compact />
      {:else if !plan && !problem}<progress></progress>
      {:else if plan}
        {#each plan.refusals as refusal, i (i)}<div class="alert">{refusal}</div>{/each}
        <p>{copy ? l('Prompt_New_Id', plan.source, plan.character) : l('Prompt', plan.source)}</p>
        <b title={l('Files_Header_TT')}>{l('Files_Header')}</b>
        <div class="files">
          {#each plan.files as [from, to] (from)}
            <div>{copy ? l('Files_Copy', from, to) : to}</div>
          {/each}
          {#if !copy && plan.params.body}<div>{l('Files_Params', plan.params.body)}</div>{/if}
          {#if copied?.total}
            <div>{copy ? l('Files_Copy_Params', copied.total, copied.details) : l('Files_Copies', copied.total)}</div>
          {/if}
        </div>
        <b title={l('Not_Scaled_Header_TT')}>{l('Not_Scaled_Header')}</b>
        {#each [...plan.notes, ...plan.params.notes] as note, i (i)}<p>{note}</p>{/each}
        <p class="alert">{l('Undo_Note')}</p>
      {/if}
    </div>
  {/if}
</Dialog>

<style>
  .scale,
  .waiting {
    display: grid;
    gap: 0.55em;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6em;
    align-items: center;
  }
  .input {
    width: 7em;
  }
  .parts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(17em, 1fr));
    gap: 0.45em;
  }
  p {
    margin: 0;
  }
  .files {
    max-height: 9em;
    overflow: auto;
    overflow-wrap: anywhere;
  }
  .alert {
    color: var(--warning, currentColor);
  }
  progress {
    width: 100%;
  }
</style>
