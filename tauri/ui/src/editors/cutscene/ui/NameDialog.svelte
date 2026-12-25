<!-- The name of a new, copied or renamed cutscene or cut, and for a starter also the cut it is made from (`DrawNamePopup` of
     `CutsceneListView.cs`). -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { resource, type ProjectApi } from '$lib/api'
  import { Combo, Dialog, Progress, t, TextField, tooltip } from '$lib/kit'
  import { Job, report } from '$lib/shell'
  import type { CheckedCutsceneName, CutsceneNaming } from '../../../bindings/ed-cutscene/ui'

  interface Props {
    api: ProjectApi
    view: number
    naming: CutsceneNaming
    cutscene: number
    /** The cut it is for, or that it comes after. */
    cut: number | null
    onclose: () => void
  }
  let { api, view, naming, cutscene, cut, onclose }: Props = $props()

  const isRename = $derived(naming === 'RenameFile' || naming === 'RenameCut')
  const isStarter = $derived(naming === 'StarterFile' || naming === 'StarterCut')
  const label = $derived(
    t(isRename ? 'CUTSCENE_Name_Rename' : naming.startsWith('Paste') ? 'CUTSCENE_Name_Paste' : 'CUTSCENE_Name_Create'),
  )

  let open = $state(true)
  let about = $state('')
  let name = $state('')
  let checked = $state.raw<CheckedCutsceneName>()
  let round = 0

  async function check(next: string) {
    // Leaving the field with a press on the button must not disable that again
    if (round && next === name) return
    const mine = ++round
    name = next
    checked = undefined
    const answer = await api.call('cutscene/name/check', { naming, cutscene, cut, name: next })
    if (mine === round) checked = answer
  }
  onMount(() => {
    void api
      .call('cutscene/name/suggest', { naming, cutscene, cut })
      .then((suggested) => {
        about = suggested.about
        // Another one can be typed by now
        if (!round) return check(suggested.name)
      })
      .catch(report)
  })
  $effect(() => {
    if (!open) onclose()
  })

  // The cut that a starter is made from

  const starters = resource(async () => (isStarter ? await api.call('cutscene/starters', { view }) : undefined), {
    outdated: (event) => event.kind === 'view-changed' && event.project === api.id && event.editor === 'cutscene',
  })
  const reading = new Job<unknown>()
  $effect(() => {
    if (starters.value && !starters.value.isRead && !reading.running && !reading.round)
      void reading.run((options) => api.startTask('cutscene/templates/read', undefined, options))
  })
  let starter = $state(0)
  const choices = $derived((starters.value?.starters ?? []).map((label, index) => ({ value: String(index), label })))

  const blocked = $derived.by(() => {
    if (!checked || checked.isSame) return true
    return checked.refusal ?? (isStarter && !choices.length)
  })
</script>

<Dialog
  bind:open
  title={label}
  apply={label}
  cancel={t('CUTSCENE_Name_Cancel')}
  width={32}
  blocked={blocked === true ? about : blocked}
  onapply={() =>
    api.startTask('cutscene/name/apply', {
      view,
      naming,
      cutscene,
      cut,
      name,
      starter: isStarter ? starter : null,
    }).done}
>
  <div class="fields">
    <div class="name" oninput={(event) => void check((event.target as HTMLInputElement).value).catch(report)}>
      <p>{about}</p>
      <TextField value={name} label={about} error={checked?.refusal ?? undefined} maxlength={64} oncommit={check} />
    </div>
    {#if checked?.hint && !checked.refusal}<p class="muted">{checked.hint}</p>{/if}
    {#if isStarter}
      <div class="name" {@attach tooltip({ text: t('CUTSCENE_Starter_From_TT'), wide: true })}>
        <p>{t('CUTSCENE_Starter_From')}</p>
        {#if choices.length}
          <Combo
            value={String(starter)}
            options={choices}
            label={t('CUTSCENE_Starter_From')}
            onselect={(value) => void (starter = Number(value))}
          />
        {:else if starters.value?.isRead || reading.error}
          <p class="muted">{reading.error?.message ?? t('CUTSCENE_Starter_None')}</p>
        {:else}
          <Progress value={reading.info?.progress ?? null} label={t('CUTSCENE_Starter_Reading')} />
        {/if}
      </div>
    {/if}
  </div>
</Dialog>

<style>
  .fields,
  .name {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  p {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .muted {
    color: var(--kit-muted);
  }
</style>
