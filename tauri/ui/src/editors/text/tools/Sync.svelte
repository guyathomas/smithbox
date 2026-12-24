<!-- Language Sync: takes what is new or changed in one language over into others (`TextLanguageSyncTool.cs`). -->
<script lang="ts">
  import { Button, Checkbox, ErrorPanel, finishEdits, Progress, Select, t, TextField } from '$lib/kit'
  import { settingsOf, useText } from '../ui/shared.svelte'
  import { useLanguages } from './languages.svelte'
  import { languageOptions } from './options'
  import Section from './Section.svelte'
  import { formsOf } from './state.svelte'

  const { api, view } = useText()
  const form = $derived(formsOf(api.id, view.view))
  const job = $derived(form.syncing)
  const languages = useLanguages(api)
  const settings = settingsOf([
    'TextEditor_LanguageSync_IncludeDefaultEntries',
    'TextEditor_LanguageSync_IncludeUniqueEntries',
    'TextEditor_LanguageSync_IncludeModifiedEntries',
    'TextEditor_Language_Sync_Apply_Prefix',
    'TextEditor_Language_Sync_Prefix',
  ])
  const options = [
    ['TextEditor_LanguageSync_IncludeDefaultEntries', 'Include_Default'],
    ['TextEditor_LanguageSync_IncludeUniqueEntries', 'Include_Added'],
    ['TextEditor_LanguageSync_IncludeModifiedEntries', 'Include_Modified'],
    ['TextEditor_Language_Sync_Apply_Prefix', 'Apply_Prefix'],
  ] as const

  const source = $derived(form.syncSource ?? languages.primary)
  const others = $derived(languages.all.filter(({ category }) => category !== source))
  const targets = $derived(others.map(({ category }) => category).filter((one) => form.syncTargets.includes(one)))
  const turn = (language: number, on: boolean) => {
    const rest = form.syncTargets.filter((one) => one !== language)
    form.syncTargets = on ? [...rest, language] : rest
  }

  async function sync() {
    // The prefix may not have been left yet
    finishEdits()
    if (source === undefined) return
    form.synced = undefined
    const args = { view: view.view, source, targets }
    await job.run((options) => {
      const task = api.startTask('text/sync/run', args, options)
      task.done.then(
        (synced) => void (form.synced = synced),
        () => {},
      )
      return task
    })
  }
</script>

<div class="tool">
  <p class="hint">{t('TEXT_LanguageSync_Hint')}</p>
  <Section title={t('TEXT_LanguageSync_Header_Source_Lang')} tip={t('TEXT_LanguageSync_Header_Source_Lang_TT')}>
    <Select
      value={String(source ?? '')}
      options={languageOptions(languages.all)}
      onselect={(value) => void (form.syncSource = Number(value))}
      label={t('TEXT_LanguageSync_Header_Source_Lang')}
    />
  </Section>
  <Section title={t('TEXT_LanguageSync_Header_Target_Lang')} tip={t('TEXT_LanguageSync_Header_Target_Lang_TT')}>
    <Checkbox
      checked={targets.length > 0 && targets.length === others.length}
      mixed={targets.length > 0 && targets.length < others.length}
      onchange={(on) => void (form.syncTargets = on ? others.map(({ category }) => category) : [])}
    >
      {t('TEXT_Sync_All_Languages')}
    </Checkbox>
    <div class="languages">
      {#each others as { category, name } (category)}
        <Checkbox
          checked={targets.includes(category)}
          target={category}
          onchange={(on, language) => turn(language, on)}
          tip={t('TEXT_LanguageSync_Lang_Select_TT')}
        >
          {name}
        </Checkbox>
      {/each}
    </div>
  </Section>
  <Section title={t('TEXT_LanguageSync_Header_Options')}>
    {#each options as [key, name] (key)}
      <Checkbox
        checked={settings.values[key] ?? false}
        onchange={(on) => settings.set({ [key]: on })}
        tip={t(`TEXT_LanguageSync_Checkbox_${name}_TT`)}
      >
        {t(`TEXT_LanguageSync_Checkbox_${name}`)}
      </Checkbox>
    {/each}
  </Section>
  {#if settings.values.TextEditor_Language_Sync_Apply_Prefix}
    <Section title={t('TEXT_LanguageSync_Header_Sync_Prefix')} tip={t('TEXT_LanguageSync_Header_Sync_Prefix_TT')}>
      <TextField
        value={settings.values.TextEditor_Language_Sync_Prefix ?? ''}
        label={t('TEXT_LanguageSync_Header_Sync_Prefix')}
        oncommit={(text) => settings.set({ TextEditor_Language_Sync_Prefix: text })}
      />
    </Section>
  {/if}
  <div>
    <Button
      primary
      tip={t('TEXT_LanguageSync_Action_Sync_TT')}
      disabled={job.running || (!targets.length && t('TEXT_Sync_No_Target'))}
      onclick={sync}
    >
      {t('TEXT_LanguageSync_Action_Sync')}
    </Button>
  </div>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('TEXT_Tools_Language_Sync')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? languages.error}<ErrorPanel error={job.error ?? languages.error} compact />{/if}
  {#if form.synced}
    <div role="status">
      {#each form.synced.messages as message, at (at)}<p>{message}</p>{:else}<p>{t('TEXT_Sync_Nothing')}</p>{/each}
    </div>
  {/if}
</div>

<style>
  .tool {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 0.7rem;
    min-width: 0;
    padding: 0.4rem;
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--kit-muted);
  }

  .languages {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
    gap: 0.2rem;
  }
</style>
