<!-- What can give an argument of an operation its value: a function of the row, a variable, or a text as it is. -->
<script lang="ts" module>
  // By function, for all arguments. As in the C# it stays for the next time
  const args = $state<Record<string, string[]>>({})
</script>

<script lang="ts">
  import { tick } from 'svelte'
  import { Button, IconButton, Popup, t, TextField } from '$lib/kit'
  import type { MassEditHelp } from '../../../bindings/ed-param/mass_edit_engine'
  import { isFilled, writeArgument } from './autofill'
  import AutofillEntry from './AutofillEntry.svelte'
  import type { Help } from './engine'

  interface Props {
    help: MassEditHelp
    label: string
    onfill: (text: string) => void
  }

  let { help, label, onfill }: Props = $props()

  let open = $state(false)
  let button = $state<HTMLButtonElement>()
  let box = $state<HTMLDivElement>()
  let literal = $state('')

  const functions = $derived(help.operations.filter(({ kind }) => kind === 'Argument'))
  const given = (entry: Help) => args[entry.name] ?? entry.args.map(() => '')

  /** With the focus in it, Escape closes this menu and not the one around it. */
  async function toggle() {
    open = !open
    await tick()
    box?.focus({ preventScroll: true })
  }

  function fill(text: string) {
    open = false
    onfill(text)
  }
</script>

<IconButton
  plain
  bind:element={button}
  icon="CaretDown"
  label={t('PARAM_MassEdit_AutoFill_Fill_Argument', label)}
  aria-haspopup="dialog"
  aria-expanded={open}
  onclick={toggle}
/>
<Popup bind:open anchor={button} role="dialog" aria-label={label}>
  <div class="argument" bind:this={box} tabindex="-1" data-focus-home>
    {#each functions as entry (entry.name)}
      <AutofillEntry
        {entry}
        {help}
        args={given(entry)}
        disabled={!isFilled(entry, given(entry)) && t('PARAM_MassEdit_AutoFill_Missing_Arguments')}
        onchange={(index, text) => {
          args[entry.name] = given(entry).with(index, text)
        }}
        onchoose={() => fill(writeArgument(entry, given(entry)))}
      />
    {/each}
    {#if help.variables.length}
      <h3>{t('PARAM_MassEdit_AutoFill_Defined_Variables')}</h3>
      {#each help.variables as { name, value } (name)}
        <Button plain onclick={() => fill(`$${name}`)}>{name} ({value})</Button>
      {/each}
    {/if}
    <div class="literal">
      <Button plain onclick={() => fill(`"${literal}"`)}>{t('PARAM_MassEdit_AutoFill_Exactly')}</Button>
      <TextField
        value={literal}
        oncommit={(text) => void (literal = text)}
        label={t('PARAM_MassEdit_AutoFill_LiteralVal_Hint')}
        placeholder={t('PARAM_MassEdit_AutoFill_LiteralVal_Hint')}
      />
    </div>
  </div>
</Popup>

<style>
  .argument {
    width: min(28rem, 90vw);
    padding: 0.4rem 0.6rem;
  }

  .argument:focus {
    outline: none;
  }

  h3 {
    margin: 0.4rem 0 0.2rem;
    border-top: 1px solid var(--kit-line);
    font: inherit;
    font-weight: 600;
  }

  .literal {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    margin-top: 0.3rem;
    padding-top: 0.3rem;
    border-top: 1px solid var(--kit-line);
  }
</style>
