<script lang="ts">
  import { untrack } from 'svelte'
  import { useProject, type TaskOptions } from '$lib/api'
  import { Checkbox, t } from '$lib/kit'
  import { settingsOf, useView } from '$lib/shell'
  import type { MergeConflicts, MergeFrom } from '../../bindings/ed-text/tools'
  import { editorForm } from './forms.svelte'
  import type { MergePrefix } from './folder'
  import MergePanel from './MergePanel.svelte'
  import type { FileMergeEditor, SourceKind } from './types'

  type Prefix = MergePrefix | 'MaterialEditor'
  interface Props {
    editor: FileMergeEditor
    settings: Prefix
    hint: string
    extensions: string[]
    sourcePrefix?: string
    sources?: SourceKind[]
  }
  let { editor, settings, hint, extensions, sourcePrefix = 'MERGE', sources }: Props = $props()
  const api = useProject()
  const view = useView()
  const form = $derived(editorForm(api.id, editor, view.view))
  const prefix = untrack(() => settings)
  const sourceKey = `${prefix}_Merge_Source_Type` as const
  const conflictKey = `${prefix}_Merge_Conflict_Mode` as const
  const removeKey = `${prefix}_Merge_Include_Removals` as const
  const folder = prefix === 'MaterialEditor' ? undefined : (`${prefix}_Merge_Last_Folder` as const)
  const keys = [
    sourceKey,
    conflictKey,
    removeKey,
    'TimeActEditor_Merge_Include_Clips',
    'EmevdEditor_Merge_Lines',
    'EsdEditor_Merge_Lists',
    'FxEditor_Merge_Bring_Resources',
    'MaterialEditor_Merge_Include_Additions',
  ] as const
  const saved = settingsOf(keys)
  const removals = $derived(saved.values[removeKey] ?? false)
  const additions = $derived(
    prefix !== 'MaterialEditor' || (saved.values.MaterialEditor_Merge_Include_Additions ?? true),
  )
  const clips = $derived(prefix !== 'TimeActEditor' || (saved.values.TimeActEditor_Merge_Include_Clips ?? true))
  let panel: MergePanel

  function analyse(from: MergeFrom, conflicts: MergeConflicts, options: TaskOptions) {
    return api.startTask(
      `${editor}/merge/analyse`,
      { view: view.view, from, conflicts, removals, additions, clips },
      options,
    )
  }

  const apply = (run: number) => api.startTask(`${editor}/merge/apply`, { view: view.view, run }).done
</script>

{#snippet options(kind: MergeFrom['kind'])}
  {#if prefix === 'MaterialEditor'}
    <Checkbox
      checked={additions}
      tip={t('MAT_Merge_Include_Additions_TT')}
      onchange={(on) => {
        saved.set({ MaterialEditor_Merge_Include_Additions: on })
        panel.clear()
      }}
    >
      {t('MAT_Merge_Include_Additions')}
    </Checkbox>
  {/if}
  {#if prefix !== 'MaterialEditor' || kind === 'Project'}
    <Checkbox
      checked={removals}
      tip={t(prefix === 'MaterialEditor' ? 'MAT_Merge_Include_Removals_TT' : 'MERGE_Include_Removals_TT')}
      onchange={(on) => {
        saved.set({ [removeKey]: on })
        panel.clear()
      }}
    >
      {t(prefix === 'MaterialEditor' ? 'MAT_Merge_Include_Removals' : 'MERGE_Include_Removals')}
    </Checkbox>
  {/if}
  {#if prefix === 'EmevdEditor'}
    <Checkbox
      checked={saved.values.EmevdEditor_Merge_Lines ?? true}
      tip={t('EMEVD_Merge_Lines_TT')}
      onchange={(on) => {
        saved.set({ EmevdEditor_Merge_Lines: on })
        panel.clear()
      }}
    >
      {t('EMEVD_Merge_Lines')}
    </Checkbox>
  {/if}
  {#if prefix === 'EsdEditor'}
    <Checkbox
      checked={saved.values.EsdEditor_Merge_Lists ?? true}
      tip={t('ESD_Merge_Lists_TT')}
      onchange={(on) => {
        saved.set({ EsdEditor_Merge_Lists: on })
        panel.clear()
      }}
    >
      {t('ESD_Merge_Lists')}
    </Checkbox>
  {/if}
  {#if prefix === 'FxEditor'}
    <Checkbox
      checked={saved.values.FxEditor_Merge_Bring_Resources ?? true}
      tip={t('FX_Merge_Bring_Resources_TT')}
      onchange={(on) => {
        saved.set({ FxEditor_Merge_Bring_Resources: on })
        panel.clear()
      }}
    >
      {t('FX_Merge_Bring_Resources')}
    </Checkbox>
    <p>{t('FX_Merge_Apply_TT')}</p>
  {/if}
  {#if prefix === 'TimeActEditor'}
    <Checkbox
      checked={clips}
      tip={t('TAE_Merge_Include_Clips_TT')}
      onchange={(on) => {
        saved.set({ TimeActEditor_Merge_Include_Clips: on })
        panel.clear()
      }}
    >
      {t('TAE_Merge_Include_Clips')}
    </Checkbox>
  {/if}
{/snippet}

<MergePanel
  bind:this={panel!}
  {editor}
  {form}
  {hint}
  {extensions}
  {sourcePrefix}
  {folder}
  {sources}
  source={saved.values[sourceKey] ?? 0}
  conflicts={saved.values[conflictKey] ?? 0}
  onsource={(source) => saved.set({ [sourceKey]: source })}
  onconflicts={(mode) => saved.set({ [conflictKey]: mode })}
  {options}
  {analyse}
  {apply}
/>
