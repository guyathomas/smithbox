<!-- Text Merge: the texts of another project, a mod or an export (`TextMerge.cs`). -->
<script lang="ts">
  import { resource } from '$lib/api'
  import { Button, Checkbox, ErrorPanel, Progress, Section, t } from '$lib/kit'
  import { MergePanel } from '$lib/merge'
  import type { MergeConflicts, MergeFrom } from '../../../bindings/ed-text/tools'
  import { settingsOf, useText } from '../ui/shared.svelte'
  import { formsOf } from './state.svelte'

  const { api, view } = useText()
  const form = $derived(formsOf(api.id, view.view))
  const settings = settingsOf(['TextEditor_Merge_Source_Type', 'TextEditor_Merge_Conflict_Mode'])
  const saved = settingsOf(['TextEditor_Merge_Languages'])
  const answer = resource(() => api.call('text/merge/languages'), {
    outdated: ({ kind }) => kind === 'settings-changed' || kind === 'locale-changed' || kind === 'files-changed',
  })
  const languages = $derived(answer.value ?? [])
  let panel: MergePanel

  function choose(keys: string[]) {
    saved.set({ TextEditor_Merge_Languages: keys.join(',') })
    // It covers the languages that were chosen when it was made
    panel.clear()
  }
  const turn = (key: string, on: boolean) => {
    const rest = languages.filter((one) => one.chosen && one.key !== key).map((one) => one.key)
    choose(on ? [...rest, key] : rest)
  }

  function fill(run: Parameters<typeof form.filling.run>[0]) {
    void form.filling.run(run)
  }
  /** Looks for what the other languages lack now. */
  function look() {
    form.gaps = undefined
    fill((options) => {
      const task = api.startTask('text/merge/gaps', { view: view.view }, options)
      task.done.then(
        (gaps) => void (form.gaps = gaps ?? undefined),
        () => {},
      )
      return task
    })
  }
  function add() {
    form.gaps = undefined
    fill((options) => {
      const task = api.startTask('text/merge/fill', { view: view.view }, options)
      task.done.then(
        (message) => void (form.merge.messages = [message]),
        () => {},
      )
      return task
    })
  }

  const apply = (run: number) => api.call('text/merge/apply', { view: view.view, run })
  function analyse(from: MergeFrom, conflicts: MergeConflicts, options: Parameters<typeof api.startTask>[2]) {
    form.gaps = undefined
    const chosen = languages.filter((one) => one.chosen).map((one) => one.category)
    return api.startTask('text/merge/analyse', { view: view.view, from, languages: chosen, conflicts }, options)
  }
</script>

{#snippet options(kind: MergeFrom['kind'])}
  <p>{t('TEXT_TextMerge_Languages_Label')}</p>
  {#if kind === 'File'}
    <p class="muted">{t('TEXT_TextMerge_Languages_Json')}</p>
  {:else}
    <div class="languages">
      {#each languages as { key, name, chosen, primary } (key)}
        <Checkbox checked={chosen} target={key} onchange={(on, one) => turn(one, on)}>
          {primary ? t('TEXT_TextMerge_Language_Primary', name) : name}
        </Checkbox>
      {/each}
    </div>
    <div class="buttons">
      <Button tip={t('TEXT_TextMerge_Languages_All_TT')} onclick={() => choose(languages.map(({ key }) => key))}>
        {t('TEXT_TextMerge_Languages_All')}
      </Button>
      <Button
        tip={t('TEXT_TextMerge_Languages_Primary_TT')}
        onclick={() => choose(languages.filter(({ primary }) => primary).map(({ key }) => key))}
      >
        {t('TEXT_TextMerge_Languages_Primary')}
      </Button>
    </div>
  {/if}
{/snippet}

<MergePanel
  bind:this={panel!}
  editor="text"
  form={form.merge}
  hint={t('TEXT_TextMerge_Hint')}
  source={settings.values.TextEditor_Merge_Source_Type ?? 0}
  conflicts={settings.values.TextEditor_Merge_Conflict_Mode ?? 0}
  onsource={(source) => settings.set({ TextEditor_Merge_Source_Type: source })}
  onconflicts={(mode) => settings.set({ TextEditor_Merge_Conflict_Mode: mode })}
  extensions={['json']}
  {options}
  {analyse}
  {apply}
  onapplied={look}
>
  {#if form.filling.running}
    <Progress
      value={form.filling.info?.progress ?? null}
      label={t('TEXT_TextMerge_Header_Fill')}
      message={form.filling.info?.message}
      oncancel={() => form.filling.cancel()}
    />
  {/if}
  {#if form.filling.error ?? answer.error}<ErrorPanel error={form.filling.error ?? answer.error} compact />{/if}
  {#if form.gaps}
    <Section title={t('TEXT_TextMerge_Header_Fill')} tip={t('TEXT_TextMerge_Header_Fill_TT')}>
      <p>{t('TEXT_TextMerge_Fill_Hint', form.gaps.entries, form.gaps.gaps)}</p>
      <div class="buttons">
        <Button primary tip={t('TEXT_TextMerge_Action_Fill_TT')} onclick={add}>
          {t('TEXT_TextMerge_Action_Fill')}
        </Button>
        <Button tip={t('TEXT_TextMerge_Action_Fill_Dismiss_TT')} onclick={() => void (form.gaps = undefined)}>
          {t('TEXT_TextMerge_Action_Fill_Dismiss')}
        </Button>
      </div>
    </Section>
  {/if}
</MergePanel>

<style>
  p {
    margin: 0;
  }

  .muted {
    color: var(--kit-muted);
  }

  .languages {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
    gap: 0.2rem;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
