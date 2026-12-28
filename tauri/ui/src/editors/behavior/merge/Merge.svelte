<!-- Compare a saved behavior before accepting changes. All file access and graph edits run in Rust. -->
<script lang="ts">
  import { callApp, platform, resource } from '$lib/api'
  import { Button, ErrorPanel, Progress, Section, Select, t, tooltip } from '$lib/kit'
  import { useBehavior, useComparison } from '../ui/shared.svelte'
  import { formsOf } from '../tools/state.svelte'
  import Page from '../tools/Page.svelte'
  import Choice from '../tools/Choice.svelte'
  import type { Picker } from './form.svelte'
  import Review from './Review.svelte'

  const behavior = useBehavior()
  const { api, of, options, info, havok } = behavior
  const form = formsOf(api.id, of.view).merge
  useComparison(behavior)
  const state = resource(
    () => {
      void [form.round, options.changes.round]
      return api.call('behavior/merge/state', of)
    },
    {
      outdated: (event) =>
        havok.isMine(event) ||
        (event.kind === 'doc-changed' && event.project === api.id && event.docs.includes(info.value?.doc ?? -1)) ||
        (event.kind === 'files-changed' && event.project === api.id),
    },
  )
  const shown = $derived(state.value)
  const external = $derived(form.external || shown?.original === false)
  const blocked = $derived(
    form.running || !shown || shown.unsaved || !form.source.input || (external && !form.base.input),
  )
  const last = 'BehaviorEditor_Merge_Last_Folder'
  const basename = (name: string) =>
    name
      .split(/[\\/]/)
      .pop()
      ?.replace(/\.dcx$/i, '')
      .toLowerCase()
  async function forget() {
    form.result = undefined
    if (shown?.review) await api.call('behavior/merge/forget', of)
  }

  function pick(input: Picker) {
    const wanted = basename(shown?.file ?? '')
    return form.act(async () => {
      const values = await callApp('settings/get', { keys: [last] })
      const path = await platform.pickFile({
        title: t('HAVOK_Merge_Pick'),
        place: 'behavior-merge',
        folder: values[last],
        filters: [{ name: 'HKX, BEHBND, DCX', extensions: ['hkx', 'behbnd', 'dcx'] }],
      })
      if (!path || formsOf(api.id, of.view).merge !== form) return
      const folder = path.slice(0, Math.max(0, path.lastIndexOf('/'), path.lastIndexOf('\\')))
      await callApp('settings/set', { values: { [last]: folder } })
      await forget()
      input.path = path
      input.entry = ''
      input.entries = []
      const entries = await form.wait(api.startTask('behavior/merge/files', { path }))
      input.entries = entries
      input.entry = entries.find((entry) => basename(entry) === wanted) ?? entries[0] ?? ''
    })
  }

  function analyse() {
    const source = form.source.input
    if (!source || blocked) return
    const base = external ? form.base.input : null
    return form.act(async () => {
      form.result = undefined
      const review = await form.wait(
        api.startTask(
          'behavior/merge/analyse',
          { ...of, source, base },
          {
            onprogress: (info) => void (form.info = info),
          },
        ),
      )
      form.filter = review.conflicts ? 'Conflict' : 'All'
      form.text = ''
    })
  }
</script>

{#snippet picker(input: Picker, label: string)}
  <div class="line">
    <Button disabled={form.running} onclick={() => pick(input)} tip={t('HAVOK_Merge_Pick_TT')}>
      {t('HAVOK_Merge_Pick')}
    </Button>
    <span class="kit-cut" {@attach tooltip(input.path)}>{input.path || t('HAVOK_Merge_No_File')}</span>
  </div>
  {#if input.entries.length > 1}
    <Select
      value={input.entry}
      {label}
      tip={t('HAVOK_Merge_Entry_TT')}
      disabled={form.running}
      options={input.entries.map((value) => ({ value, label: value }))}
      onselect={(value) =>
        form.act(async () => {
          await forget()
          input.entry = value
        })}
    />
  {:else if input.path && !input.entries.length && !form.running}
    <p class="warning">{t('HAVOK_Merge_No_Behaviors')}</p>
  {/if}
{/snippet}

<Page hint={t('HAVOK_Merge_Hint')}>
  {#if form.error ?? state.error}
    <ErrorPanel compact error={form.error ?? state.error} />
  {/if}
  {#if shown === null}
    <p class="hint">{t('HAVOK_Scope_Needs_File')}</p>
  {:else if shown}
    <Section title={t('HAVOK_Merge_Source_Header')} tip={t('HAVOK_Merge_Source_Header_TT')}>
      {@render picker(form.source, t('HAVOK_Merge_Source_Header'))}
    </Section>
    <Section title={t('HAVOK_Merge_Base_Header')} tip={t('HAVOK_Merge_Base_Header_TT')}>
      {#if shown.original === false}
        <p class="warning">{t('HAVOK_Merge_Base_Not_In_Game')}</p>
      {:else}
        <Choice
          label={t('HAVOK_Merge_Base_Header')}
          value={external ? 'File' : 'Game'}
          options={(['Game', 'File'] as const).map((value) => ({
            value,
            label: t(`HAVOK_Merge_Base_${value}`),
            disabled: form.running,
          }))}
          onselect={(choice) =>
            void form.act(async () => {
              await forget()
              form.external = choice === 'File'
            })}
        />
      {/if}
      {#if external}
        {@render picker(form.base, t('HAVOK_Merge_Base_Header'))}
      {/if}
    </Section>
    {#if shown.unsaved}<p class="warning">{t('HAVOK_Merge_Save_First')}</p>{/if}
    <div class="buttons">
      <Button primary disabled={blocked} onclick={analyse} tip={t('HAVOK_Merge_Analyze_TT')}>
        {t('HAVOK_Merge_Analyze')}
      </Button>
      {#if form.task}
        <Button onclick={() => form.task?.cancel()}>Cancel</Button>
      {/if}
    </div>
    {#if form.task}
      <Progress value={form.info?.progress ?? null} label={t('HAVOK_Merge_Header')} message={form.info?.message} />
    {/if}
    {#if form.result}
      <p role="status">Applied {form.result.applied} changes to {form.resultFile}.</p>
      {#each form.result.problems as message, i (i)}<p class="warning">{message}</p>{/each}
      {#each form.result.notes as message, i (i)}<p>{message}</p>{/each}
    {/if}
    {#if shown.review}
      {#key shown.review.id.run}<Review {form} file={shown.file} plan={shown.review} />{/key}
    {/if}
  {/if}
</Page>
