<!-- The test of a transition or an argument of a command: as text, each value in it, and its bytecode. -->
<script lang="ts">
  import { t, TextField, tooltip } from '$lib/kit'
  import type { EsdBlockAt, EsdExpression } from '../../../bindings/ed-esd/ui'
  import type { Esd } from './shared.svelte'
  import ValueField from './ValueField.svelte'

  interface Props {
    esd: Esd
    block: EsdBlockAt
    arg: number | null
    label: string
    expression: EsdExpression
    /** The fields for the text and the values. */
    fields?: boolean
    bytecode: boolean
  }

  let { esd, block, arg, label, expression, fields = true, bytecode }: Props = $props()
</script>

{#if expression.text === null}
  <p class="warning">{t('ESD_Properties_Undecoded')}</p>
  <p class="bytes">{expression.bytes}</p>
{:else}
  {#if fields}
    <div {@attach tooltip({ text: t(arg === null ? 'ESD_Properties_Test_TT' : 'ESD_Text_Hint'), wide: true })}>
      <TextField
        value={expression.text}
        target={{ block, arg }}
        {label}
        oncommit={(text, { block, arg }) => esd.edit(block, { kind: 'SetText', arg, text })}
      />
    </div>
    {#if expression.values.length}
      <dl>
        {#each expression.values as value (value.path.join('/'))}
          <dt {@attach tooltip([value.what, value.comment].filter(Boolean).join('\n') || undefined)}>{value.label}</dt>
          <dd><ValueField {esd} {block} {arg} {value} /></dd>
        {/each}
      </dl>
    {/if}
  {/if}
  {#if bytecode}
    <div class="bytes">
      {#each expression.code as { depth, op, text }, at (at)}
        <div style:padding-left="{depth}rem"><span class="op">{op}</span> {text}</div>
      {/each}
      <div class="op">{expression.bytes}</div>
    </div>
  {/if}
{/if}

<style>
  p {
    margin: 0.2rem 0;
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }

  .bytes {
    margin: 0.3rem 0;
    font-family: monospace;
    overflow-wrap: anywhere;
    user-select: text;
  }

  .op {
    color: var(--kit-muted);
  }

  dl {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
    gap: 0.3rem 0.6rem;
    margin: 0.3rem 0;
  }

  dt {
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  dd {
    min-width: 0;
    margin: 0;
  }
</style>
