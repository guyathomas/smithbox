<!-- Additional controls and validation for the selected file. -->
<script lang="ts">
  import { resource, useProject } from '$lib/api'
  import { ErrorPanel, Select, t, tooltip } from '$lib/kit'
  import { useView } from '$lib/shell'
  import type { MergeForm } from './state.svelte'
  import type { FileMergeEditor } from './types'

  interface Props {
    editor: FileMergeEditor
    form: MergeForm
    run: number
    group: number
    act: (what: () => Promise<unknown>) => Promise<void>
  }
  let { editor, form, run, group, act }: Props = $props()
  const api = useProject()
  const view = useView()
  const request = $derived({ view: view.view, run, group })
  const data = resource(
    () => {
      void form.round
      return api.call(`${editor}/merge/details`, request)
    },
    { outdated: ({ kind }) => kind === 'locale-changed' },
  )
  function set(key: string, value: string) {
    const target = { ...request, key, value }
    return act(() => api.call(`${editor}/merge/option`, target))
  }
</script>

{#if data.error}<ErrorPanel error={data.error} compact />{/if}
{#if data.value}
  <div class="controls">
    {#each data.value.controls as control (control.key)}
      <span>{control.label}</span>
      <Select
        label={control.label}
        value={control.value}
        options={control.options.map(([value, label]) => ({ value, label }))}
        target={control.key}
        onselect={(value, key) => set(key, value)}
      />
    {/each}
  </div>
  {#if data.value.comparisons.length}
    <div class="comparison">
      <table>
        <thead>
          <tr>
            {#each ['Entry', 'Vanilla', 'Mine', 'Theirs'] as field}
              <th>{t('MAT_Merge_Column_' + field)}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each data.value.comparisons as [entry, values]}
            <tr>
              <th scope="row">{entry}</th>
              {#each values as value}<td>{value ?? t('MAT_Merge_Absent')}</td>{/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  <div class="notices">
    {#each data.value.notices as notice, i (i)}
      <p {@attach tooltip(notice.details || undefined)}>{notice.text}</p>
    {/each}
  </div>
{/if}

<style>
  .controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
  .comparison {
    max-height: 11rem;
    overflow: auto;
  }
  th,
  td {
    text-align: start;
    vertical-align: top;
    overflow-wrap: anywhere;
    padding: 0.2rem 0.4rem;
  }
  thead th {
    position: sticky;
    top: 0;
    background: var(--ImGui_WindowBg);
    color: var(--kit-muted);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  tbody tr {
    border-top: 1px solid var(--kit-line);
  }
  .notices {
    max-height: 8rem;
    overflow: auto;
    color: var(--kit-warning);
  }
  p {
    margin: 0;
  }
</style>
