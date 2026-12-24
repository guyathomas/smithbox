<!-- Saves lines of the event as one of the project's templates. -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Section, t, TextField, tooltip } from '$lib/kit'
  import type { useEmevd } from '../ui/shared.svelte'
  import type { Forms } from './state.svelte'

  let { emevd, forms }: { emevd: ReturnType<typeof useEmevd>; forms: Forms } = $props()

  const { api, view } = (() => emevd)()
  const form = $derived(forms.templates)
  const job = $derived(forms.templating)
  const selected = $derived(emevd.panel?.lines.length ?? 0)

  const answer = resource(() => {
    void job.round
    return api.call('emevd/templates/check-name', form.name)
  })
  const problem = $derived(
    answer.value === 'Taken' ? t('EMEVD_TemplatesTool_Save_Exists', form.name.trim()) : undefined,
  )
  const isReady = $derived(answer.value === 'Free' && !job.running)

  async function save(selected: boolean) {
    const args = { view: view.view, name: form.name, selected }
    const failure = await job.run((options) => {
      const task = api.startTask('emevd/templates/save', args, options)
      // It is shown, as a new template is mostly looked at next
      task.done.then(
        (id) => {
          form.chosen = id
          forms.openTemplates.add(t('EMEVD_TemplatesTool_Project_Category'))
        },
        () => {},
      )
      return task
    })
    if (!failure) form.name = ''
  }
</script>

<Section title={t('EMEVD_TemplatesTool_Save_Header')} tip={t('EMEVD_TemplatesTool_Save_Header_TT')}>
  {#if emevd.panel?.event === null}
    <p>{t('EMEVD_TemplatesTool_Save_Need_Event')}</p>
  {:else if emevd.panel}
    <div oninput={(event) => void (form.name = (event.target as HTMLInputElement).value)}>
      <TextField
        value={form.name}
        label={t('EMEVD_TemplatesTool_Save_Name_Hint')}
        placeholder={t('EMEVD_TemplatesTool_Save_Name_Hint')}
        error={problem}
        oncommit={(text) => void (form.name = text)}
        {@attach tooltip(t('EMEVD_TemplatesTool_Save_Name_TT'))}
      />
    </div>
    <div class="buttons">
      <Button
        tip={t('EMEVD_TemplatesTool_Save_Selection_TT')}
        disabled={!isReady || !selected}
        onclick={() => save(true)}
      >
        {t('EMEVD_TemplatesTool_Save_Selection', selected)}
      </Button>
      <Button tip={t('EMEVD_TemplatesTool_Save_Event_TT')} disabled={!isReady} onclick={() => save(false)}>
        {t('EMEVD_TemplatesTool_Save_Event')}
      </Button>
    </div>
  {/if}
</Section>

<style>
  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
