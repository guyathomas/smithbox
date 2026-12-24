<!-- Translation Coverage: which texts of a language the others don't have, or have as they are (`TextCoverageReport.cs`). -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { Button, ErrorPanel, Progress, Select, t } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { TextCoverageFile } from '../../../bindings/ed-text/tools'
  import { run, useText } from '../ui/shared.svelte'
  import Ids from './Ids.svelte'
  import { useLanguages } from './languages.svelte'
  import { languageOptions } from './options'
  import Section from './Section.svelte'
  import { formsOf } from './state.svelte'

  const { api, view } = useText()
  const form = $derived(formsOf(api.id, view.view))
  const job = $derived(form.covering)
  const languages = useLanguages(api)
  const source = $derived(form.coverageSource ?? languages.primary)

  async function compare() {
    if (source === undefined) return
    const name = languages.all.find(({ category }) => category === source)?.language
    await job.run((options) => {
      const task = api.startTask('text/coverage', { source }, options)
      task.done.then(
        (found) => {
          form.coverage = found
          form.comparedWith = name
        },
        () => {},
      )
      return task
    })
  }

  /** What is unfolded. */
  const opened = new SvelteSet<string>()
  const toggle = (key: string) => void (opened.delete(key) || opened.add(key))

  const show = (language: string, { container, name }: TextCoverageFile, id: number) =>
    run(navigate(`text/select/${language}/${container}/${name}/${id}`, api.id))
</script>

{#snippet fold(key: string, label: string)}
  <div>
    <Button
      plain
      icon={opened.has(key) ? 'CaretDown' : 'CaretRight'}
      aria-expanded={opened.has(key)}
      onclick={() => toggle(key)}
    >
      {label}
    </Button>
  </div>
{/snippet}

<div class="tool">
  <p class="hint">{t('TEXT_Coverage_Hint')}</p>
  <Section title={t('TEXT_Coverage_Header_Source')} tip={t('TEXT_Coverage_Header_Source_TT')}>
    <Select
      value={String(source ?? '')}
      options={languageOptions(languages.all)}
      onselect={(value) => void (form.coverageSource = Number(value))}
      label={t('TEXT_Coverage_Header_Source')}
    />
    <div>
      <Button primary tip={t('TEXT_Coverage_Run_TT')} disabled={job.running} onclick={compare}>
        {t('TEXT_Coverage_Run')}
      </Button>
    </div>
  </Section>
  {#if job.running}
    <Progress
      value={job.info?.progress ?? null}
      label={t('TEXT_Tools_Translation_Coverage')}
      message={job.info?.message}
      oncancel={() => job.cancel()}
    />
  {/if}
  {#if job.error ?? languages.error}<ErrorPanel error={job.error ?? languages.error} compact />{/if}
  {#if form.coverage}
    <Section title={t('TEXT_Coverage_Header_Results')} tip={t('TEXT_Coverage_Header_Results_TT')}>
      {#each form.coverage as { language, title, missing, identical, files } (language)}
        {@render fold(language, t('TEXT_Coverage_Language_Row', title, missing, identical))}
        {#if opened.has(language)}
          <div class="inside">
            {#each files as file (`${file.container}/${file.name}/${file.containerLabel}`)}
              {const key = $derived(`${language}/${file.container}/${file.name}`)}
              {@render fold(
                key,
                t(
                  'TEXT_Coverage_File_Row',
                  file.containerLabel,
                  file.fileLabel,
                  file.missing.length,
                  file.identical.length,
                ),
              )}
              {#if opened.has(key)}
                <div class="inside">
                  <Ids
                    title={t('TEXT_Coverage_Missing_Header')}
                    ids={file.missing}
                    onselect={(id) => form.comparedWith && show(form.comparedWith, file, id)}
                  />
                  <Ids
                    title={t('TEXT_Coverage_Identical_Header')}
                    ids={file.identical}
                    onselect={(id) => show(language, file, id)}
                  />
                </div>
              {/if}
            {:else}
              <p>{t('TEXT_Coverage_Complete')}</p>
            {/each}
          </div>
        {/if}
      {:else}
        <p>{t('TEXT_Coverage_No_Languages')}</p>
      {/each}
    </Section>
  {/if}
</div>

<style>
  .tool,
  .inside {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .tool {
    flex: 1;
    gap: 0.7rem;
    padding: 0.4rem;
  }

  .inside {
    gap: 0.2rem;
    padding-left: 1rem;
  }

  p {
    margin: 0;
  }

  .hint {
    color: var(--kit-muted);
  }
</style>
