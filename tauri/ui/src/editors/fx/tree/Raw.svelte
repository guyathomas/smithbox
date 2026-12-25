<!-- The data of an action as the file has it. -->
<script lang="ts">
  import { Section, t } from '$lib/kit'
  import type { RawFxAction } from '../../../bindings/ed-fx/ui_tree'

  let { raw }: { raw: RawFxAction } = $props()
</script>

<Section title={t('FX_Inspector_Raw_Header')} tip={t('FX_Inspector_Raw_Header_TT')}>
  <pre>{raw.lines.join('\n')}</pre>
  {#each raw.words as { title, rows } (title)}
    <table>
      <caption>{title}</caption>
      <tbody>
        {#each rows as row, index (index)}
          <tr>
            <th scope="row">{index}</th>
            {#each row as text, column (column)}<td>{text}</td>{/each}
          </tr>
        {/each}
      </tbody>
    </table>
  {/each}
</Section>

<style>
  pre,
  table {
    margin: 0;
    font-family: var(--kit-mono);
    font-size: var(--kit-small);
  }

  pre {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  caption {
    padding: 0.3rem 0;
    text-align: start;
  }

  td,
  th {
    padding: 0.05rem 0.75rem 0.05rem 0;
    text-align: start;
  }

  th {
    color: var(--kit-muted);
    font-weight: normal;
  }
</style>
