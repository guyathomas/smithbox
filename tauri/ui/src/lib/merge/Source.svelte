<!-- Where to merge from: another project of the same game, the folder of a mod, or a file. -->
<script lang="ts">
  import { callApp, platform, resource, useProject } from '$lib/api'
  import { Button, ErrorPanel, Section, t } from '$lib/kit'
  import { report } from '$lib/shell'
  import type { MergeFrom } from '../../bindings/ed-text/tools'
  import Choice from './Choice.svelte'
  import type { MergeForm } from './state.svelte'

  interface Props {
    form: MergeForm
    kind: MergeFrom['kind']
    /** What can be chosen in the dialog for a file. */
    extensions: string[]
    /** Where the dialogs open: they remember it by this name. */
    place: string
    onkind: (kind: MergeFrom['kind']) => void
    /** Something else was chosen, so the plan is one of the past. */
    onchanged: () => void
  }

  let { form, kind, extensions, place, onkind, onchanged }: Props = $props()

  const api = useProject()
  const list = resource(() => callApp('project/list'), { outdated: ({ kind }) => kind === 'projects-changed' })
  const own = $derived.by(() => {
    const guid = list.value?.open.find(({ id }) => id === api.id)?.guid
    return list.value?.projects.find(({ configuration }) => configuration.guid === guid)
  })
  const others = $derived(list.value?.projects.filter((other) => own && other !== own && other.game === own.game) ?? [])

  function choose(what: 'project' | 'folder' | 'file', value: string | null) {
    if (value === null || form[what] === value) return
    form[what] = value
    onchanged()
  }
  const pick = async () => {
    if (kind === 'Folder') {
      choose(
        'folder',
        await platform.pickFolder({ title: t('TEXT_TextMerge_Browse_Folder'), place: `${place}-folder` }),
      )
    } else {
      const filters = [{ name: extensions.join(', ').toUpperCase(), extensions }]
      choose(
        'file',
        await platform.pickFile({ title: t('TEXT_TextMerge_Browse_Json'), filters, place: `${place}-file` }),
      )
    }
  }
  const button = $derived(kind === 'Folder' ? 'TEXT_TextMerge_Browse_Folder' : 'TEXT_TextMerge_Browse_Json')
  const path = $derived(kind === 'Folder' ? form.folder : form.file)

  const kinds = [
    { value: 'Project', key: 'TEXT_TextMerge_Source_Project' },
    { value: 'Folder', key: 'TEXT_TextMerge_Source_Folder' },
    { value: 'File', key: 'TEXT_TextMerge_Source_Json' },
  ] as const
</script>

<Section title={t('TEXT_TextMerge_Header_Target_Project')} tip={t('TEXT_TextMerge_Header_Target_Project_TT')}>
  <Choice
    label={t('TEXT_TextMerge_Header_Target_Project')}
    value={kind}
    options={kinds.map(({ value, key }) => ({ value, label: t(key), tip: t(`${key}_TT`) }))}
    onselect={onkind}
  />
  {#if kind !== 'Project'}
    <div class="path">
      <Button tip={t(`${button}_TT`)} onclick={() => void pick().catch(report)}>{t(button)}</Button>
      <span class="kit-cut" title={path}>{path || t('TEXT_TextMerge_No_Path')}</span>
    </div>
  {:else if list.error}
    <ErrorPanel error={list.error} compact />
  {:else if others.length}
    <div class="projects">
      <Choice
        label={t('TEXT_TextMerge_Source_Project')}
        value={form.project}
        options={others.map(({ configuration: { guid, name, projectPath } }) => ({
          value: guid,
          label: name,
          tip: projectPath,
        }))}
        onselect={(guid) => choose('project', guid)}
      />
    </div>
  {:else if list.value}
    <p>{t('TEXT_TextMerge_No_Projects')}</p>
  {/if}
</Section>

<style>
  .path {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    min-width: 0;
  }

  .projects {
    max-height: 10rem;
    overflow-y: auto;
  }

  .projects :global(.choice) {
    flex-direction: column;
  }
</style>
