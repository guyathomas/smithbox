<!-- What an import would change, before it does (`TextImportPreviewPopup.cs`). -->
<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity'
  import { resource, type ProjectApi } from '$lib/api'
  import { Button, Checkbox, Dialog, t, tooltip } from '$lib/kit'
  import { keyText } from '$lib/shell'
  import type { TextImportFile, TextImportPlan, TextImportRow } from '../../../bindings/ed-text/tools'
  import { settingsOf } from '../ui/shared.svelte'
  import { modeOptions, nameOf, scopeOptions } from './options'

  interface Props {
    api: ProjectApi
    view: number
    plan: TextImportPlan
    onclose: () => void
  }

  let { api, view, plan: first, onclose }: Props = $props()

  let open = $state(true)
  $effect(() => {
    if (!open) onclose()
  })
  const settings = settingsOf(['TextEditor_DataTransfer_Preview_Imports'])
  // Undo is still possible elsewhere while the dialog is open, so it follows the texts
  const answer = resource(() => api.call('text/import/plan', { view }), {
    outdated: (event) => event.kind === 'doc-changed' && event.project === api.id,
  })
  const plan = $derived(answer.value ?? first)
  const isUseless = $derived(!plan.added && !plan.changed)

  const opened = new SvelteSet<string>()
  const toggle = (file: string) => void (opened.delete(file) || opened.add(file))
  const rowsOf = ({ added, changed, kept }: TextImportFile) => added + changed + kept

  const empty = () => t('TEXT_ImportPreview_Empty_Text')
  const line = (text: string | null) => (text || empty()).split('\n')[0]
  const about = ({ kind, id, old, new: now }: TextImportRow) =>
    `${t(`TEXT_ImportPreview_Row_${kind}`, id)}: ${kind === 'Changed' ? `${line(old)} → ${line(now)}` : line(now)}`
  const both = ({ old, new: now }: TextImportRow) =>
    t('TEXT_ImportPreview_Row_Change_TT', old || empty(), now || empty())
</script>

<Dialog
  bind:open
  title={t('TEXT_ImportPreview_Title')}
  apply={t('TEXT_ImportPreview_Action_Apply')}
  cancel={t('TEXT_ImportPreview_Action_Cancel')}
  blocked={isUseless && t(`TEXT_ImportPreview_${plan.files.length ? 'Nothing_To_Do' : 'No_Match'}`)}
  onapply={() => api.call('text/import/apply', { view, id: first.id })}
  oncancel={() => void api.call('text/import/clear', { view }).catch(() => {})}
  width={46}
>
  <div class="parts">
    <p>
      {t(
        'TEXT_ImportPreview_Header',
        plan.name,
        plan.target,
        nameOf(modeOptions(), plan.mode),
        nameOf(scopeOptions(), plan.scope),
      )}
    </p>
    {#if plan.otherSource}
      <p class="warning">{t('TEXT_ImportPreview_Container_Mismatch', plan.otherSource, plan.target)}</p>
    {/if}
    {#if plan.files.length}
      <p>{t('TEXT_ImportPreview_Summary', plan.added, plan.changed, plan.kept, plan.identical)}</p>
      {#if plan.kept}<p>{t('TEXT_ImportPreview_Kept_Hint', plan.kept)}</p>{/if}
      <div class="files">
        <table>
          <thead>
            <tr>
              {#each ['Text_File', 'Added', 'Changed', 'Kept', 'Identical'] as column (column)}
                <th scope="col">{t(`TEXT_ImportPreview_Column_${column}`)}</th>
              {/each}
            </tr>
          </thead>
          <tbody>
            {#each plan.files as file (file.label)}
              {const isOpen = $derived(opened.has(file.label))}
              <tr>
                <td>
                  {#if rowsOf(file)}
                    <Button
                      plain
                      icon={isOpen ? 'CaretDown' : 'CaretRight'}
                      aria-expanded={isOpen}
                      onclick={() => toggle(file.label)}
                    >
                      {file.label}
                    </Button>
                  {:else}
                    <span class="flat">{file.label}</span>
                  {/if}
                </td>
                {#each [file.added, file.changed, file.kept, file.identical] as count, at (at)}
                  <td class={{ none: !count }}>{count}</td>
                {/each}
              </tr>
              {#if isOpen}
                <tr>
                  <td colspan="5">
                    <ul>
                      {#each file.rows as row, at (at)}
                        <li class="kit-cut" dir="auto" {@attach tooltip({ text: both(row), wide: true })}>
                          {about(row)}
                        </li>
                      {/each}
                      {#if rowsOf(file) > file.rows.length}
                        <li>{t('TEXT_ImportPreview_More_Rows', rowsOf(file) - file.rows.length)}</li>
                      {/if}
                    </ul>
                  </td>
                </tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
    {#if plan.unmatched.length}
      <p {@attach tooltip(plan.unmatched.slice(0, 30).join('\n'))}>
        {t('TEXT_ImportPreview_Unmatched', plan.unmatched.length)}
      </p>
    {/if}
    {#if !isUseless}<p>{t('TEXT_ImportPreview_Undo_Hint', keyText('Undo') ?? '')}</p>{/if}
    <Checkbox
      checked={settings.values.TextEditor_DataTransfer_Preview_Imports ?? true}
      onchange={(on) => settings.set({ TextEditor_DataTransfer_Preview_Imports: on })}
      tip={t('TEXT_ImportPreview_Option_Preview_TT')}
    >
      {t('TEXT_ImportPreview_Option_Preview')}
    </Checkbox>
  </div>
</Dialog>

<style>
  .parts {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  p {
    margin: 0;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .files {
    max-height: 20rem;
    overflow-y: auto;
    border: 1px solid var(--kit-line);
  }

  table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
  }

  th {
    position: sticky;
    top: 0;
    padding: 0.2rem 0.4rem;
    background: var(--ImGui_PopupBg);
    text-align: left;
  }

  th:first-child {
    width: 50%;
  }

  td {
    padding: 0.1rem 0.4rem;
  }

  .none {
    color: var(--kit-muted);
  }

  .flat {
    padding-left: 1.4rem;
  }

  ul {
    margin: 0;
    padding: 0 0 0.2rem 1.4rem;
    list-style: none;
  }
</style>
