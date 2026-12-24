<!-- Templates: patterns of events with fields to fill in, those of the game and the project's own (`EmevdTemplatesTool.cs`).
     The fields keep what is written in them until the view closes. -->
<script lang="ts">
  import { onMount } from 'svelte'
  import { resource } from '$lib/api'
  import { Button, ErrorPanel, SearchField, Section, t, tooltip } from '$lib/kit'
  import { navigate } from '$lib/shell'
  import type { EmevdTemplateInfo } from '../../../bindings/ed-emevd/tools'
  import { isMatch } from '../ui/format'
  import { run, useEmevd } from '../ui/shared.svelte'
  import { formsOf } from './state.svelte'
  import TemplateFields from './TemplateFields.svelte'
  import TemplateSave from './TemplateSave.svelte'
  import Tool from './Tool.svelte'
  import Working from './Working.svelte'

  const emevd = useEmevd()
  const { api, view } = emevd
  const forms = $derived(formsOf(api.id, view.view))
  const form = $derived(forms.templates)
  const job = $derived(forms.templating)

  onMount(() => void job.run((options) => api.startTask('emevd/templates/load', null, options)))
  const answer = resource(
    () => {
      void job.round
      return api.call('emevd/templates')
    },
    { outdated: ({ kind }) => kind === 'files-changed' },
  )
  const all = $derived(answer.value?.templates)
  const chosen = $derived(all?.find(({ id }) => id === form.chosen))
  const title = $derived(t('EMEVD_TemplatesTool_List_Header'))

  const groupOf = ({ own, category }: EmevdTemplateInfo) => (own ? t('EMEVD_TemplatesTool_Project_Category') : category)
  const groups = $derived.by(() => {
    const groups = new Map<string, EmevdTemplateInfo[]>()
    for (const template of all ?? []) {
      const { name, category, description } = template
      if (form.text.trim() && !isMatch(form.text, form.exact, [name, category, description])) continue
      const group = groupOf(template)
      groups.set(group, [...(groups.get(group) ?? []), template])
    }
    return [...groups]
  })
  const isOpen = (group: string) => !!form.text.trim() || forms.openTemplates.has(group)
  const toggle = (group: string, open: boolean) => {
    // The search opens all of them, which says nothing about the user
    if (form.text.trim()) return
    if (open) forms.openTemplates.add(group)
    else forms.openTemplates.delete(group)
  }

  const archive = (template: number) =>
    void job.run((options) => api.startTask('emevd/templates/archive', { template }, options))
</script>

<Tool hint={t('EMEVD_TemplatesTool_Hint')}>
  <Working {job} label={t('EMEVD_TemplatesTool_Header')} />
  {#if answer.error}<ErrorPanel error={answer.error} compact onretry={answer.refresh} />{/if}
  <Section {title} tip={t('EMEVD_TemplatesTool_List_Header_TT')}>
    <SearchField
      value={form.text}
      exact={form.exact}
      onfilter={(text, exact) => void Object.assign(form, { text, exact })}
      label={title}
    />
    <div class="all">
      {#if all && !all.length}<p>{t('EMEVD_TemplatesTool_None')}</p>{/if}
      {#each groups as [group, templates] (group)}
        <details open={isOpen(group)} ontoggle={(event) => toggle(group, event.currentTarget.open)}>
          <summary>{group} ({templates.length})</summary>
          {#if isOpen(group)}
            {#each templates as { id, name, description } (id)}
              <button
                type="button"
                aria-pressed={id === form.chosen}
                onclick={() => void (form.chosen = id)}
                {@attach tooltip({ text: description || name, wide: true })}
              >
                <span class="kit-cut">{name}</span>
              </button>
            {/each}
          {/if}
        </details>
      {/each}
    </div>
  </Section>
  {#if chosen}
    {const { id, link, own, source } = $derived(chosen)}
    <Section title={t('EMEVD_TemplatesTool_Selected_Header')} tip={t('EMEVD_TemplatesTool_Selected_Header_TT')}>
      <p class="name">{chosen.name}</p>
      {#if chosen.description}<p>{chosen.description}</p>{/if}
      <p>{t('EMEVD_TemplatesTool_Size', chosen.lines, chosen.fields.length, chosen.params)}</p>
      {#if source}<p>{t(`EMEVD_TemplatesTool_Source_${own ? 'Project' : 'BuiltIn'}`, source)}</p>{/if}
      {#if link || own}
        <div class="buttons">
          {#if link}
            <Button tip={t('EMEVD_TemplatesTool_Go_Source_TT')} onclick={() => run(navigate(link, api.id))}>
              {t('EMEVD_TemplatesTool_Go_Source')}
            </Button>
          {/if}
          {#if own}
            <Button tip={t('EMEVD_TemplatesTool_Archive_Backup_TT')} disabled={job.running} onclick={() => archive(id)}>
              {t('EMEVD_TemplatesTool_Archive')}
            </Button>
          {/if}
        </div>
      {/if}
    </Section>
    {#key id}
      <TemplateFields template={chosen} {emevd} {forms} />
    {/key}
  {/if}
  <TemplateSave {emevd} {forms} />
</Tool>

<style>
  .all {
    height: 14rem;
    min-height: 4rem;
    overflow: auto;
    resize: vertical;
    user-select: none;
  }

  summary {
    padding: 0.1rem 0.2rem;
    cursor: default;
  }

  .all button {
    display: flex;
    width: 100%;
    padding: 0.05rem 0.3rem 0.05rem 1.2rem;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }

  .all button:hover,
  .all button[aria-pressed='true'] {
    background: var(--ImGui_Selection);
  }

  .name {
    font-weight: bold;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
