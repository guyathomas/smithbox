<!-- The fields of one value in an expression: the value, a list for what has names, and what it refers to. The properties have
     them for each value, and the blocks in a box over one. -->
<script lang="ts">
  import { Checkbox, Combo, Icon, IconButton, t, TextField, tooltip } from '$lib/kit'
  import type { EsdBlockAt, EsdValue } from '../../../bindings/ed-esd/ui'
  import { follow, run, type Esd } from './shared.svelte'

  interface Props {
    esd: Esd
    block: EsdBlockAt
    /** The argument of a command that it is in, or null in a test. */
    arg: number | null
    value: EsdValue
  }

  let { esd, block, arg, value }: Props = $props()

  const target = $derived({ block, arg, path: value.path })
  const set = (text: string, { block, arg, path }: typeof target) =>
    esd.edit(block, { kind: 'SetValue', arg, path, text })
  const HINTS = { Int: 'Int', Bool: 'Int', Float: 'Float', Double: 'Float', Text: 'String' } as const
</script>

<div class="fields">
  <div class="value" {@attach tooltip(t(`ESD_Edit_${HINTS[value.look]}_Hint`))}>
    {#if value.look === 'Bool'}
      <Checkbox checked={value.text === '1'} onchange={(on) => run(set(on ? '1' : '0', target))}>
        <span class="unseen">{value.label}</span>
      </Checkbox>
    {/if}
    <TextField value={value.text} {target} oncommit={set} label={value.label} />
  </div>
  {#if value.options.length}
    <Combo
      value={value.text}
      text={t('ESD_Properties_Enum_Unnamed', value.text)}
      options={value.options.map(({ value, name }) => ({ value, label: `${value}: ${name}` }))}
      {target}
      onselect={set}
      label={value.what ?? value.label}
    />
  {/if}
  {#if value.role !== null || value.links.length}
    <div class="refers">
      {#if value.warning !== null}
        <span
          class="warning"
          role="img"
          aria-label={value.warning}
          {@attach tooltip({ text: value.warning, wide: true })}
        >
          <Icon name="ExclamationTriangle" />
        </span>
      {/if}
      <span class="role">{value.role ?? ''}</span>
      {#each value.links as link, at (at)}
        <IconButton
          icon={link.to.kind === 'Search' ? 'Search' : 'Link'}
          plain
          label={link.tip}
          onclick={() => run(follow(esd, link))}
        />
      {/each}
    </div>
  {/if}
</div>

<style>
  .fields {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
  }

  .value,
  .refers {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }

  .unseen {
    position: absolute;
    overflow: hidden;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
  }

  .role {
    flex: 1;
    min-width: 0;
    color: var(--kit-muted);
    overflow-wrap: anywhere;
  }

  .warning {
    color: var(--ImGui_Warning_Text_Color);
  }
</style>
