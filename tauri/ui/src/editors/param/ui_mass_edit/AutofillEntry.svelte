<!-- A filter, an operation or a function with a field for each of its arguments. -->
<script lang="ts">
  import { Button, Menu, t, TextField } from '$lib/kit'
  import type { MassEditHelp } from '../../../bindings/ed-param/mass_edit_engine'
  import AutofillArgument from './AutofillArgument.svelte'
  import type { Help } from './engine'

  interface Props {
    entry: Help
    help: MassEditHelp
    args: readonly string[]
    /** Why it can't be chosen. */
    disabled: string | false
    /** Functions can give its arguments their values. The other entries take only variables. */
    isOperation?: boolean
    onchange: (index: number, text: string) => void
    onchoose: () => void
  }

  let { entry, help, args, disabled, isOperation = false, onchange, onchoose }: Props = $props()

  /** What the field had when it got the focus. */
  let before = ''

  const name = $derived(entry.name || t('PARAM_MassEdit_AutoFill_DefaultFilter'))
  /** The menu writes the quotes, but those who write on their own have to know. */
  const tip = $derived(
    entry.name === 'replacex' ? `${entry.text}\n\n${t('PARAM_MassEdit_AutoFill_Group_Quotes')}` : entry.text,
  )
  const variables = (index: number) =>
    help.variables.map((variable) => ({
      label: `${variable.name} (${variable.value})`,
      onselect: () => onchange(index, `$${variable.name}`),
    }))
</script>

<div class="entry">
  <Button plain {disabled} {tip} onclick={onchoose}>{name}</Button>
  {#each entry.args as arg, index (index)}
    <span class="arg">
      <!-- While it is typed, so that the button can be used at once. Escape takes it back -->
      <span
        class="field"
        onfocusin={() => (before = args[index] ?? '')}
        oninput={(event) => onchange(index, (event.target as HTMLInputElement).value)}
        onkeydowncapture={(event) => event.key === 'Escape' && !event.isComposing && onchange(index, before)}
      >
        <TextField
          value={args[index] ?? ''}
          oncommit={(text) => onchange(index, text)}
          label={`${name}: ${arg}`}
          placeholder={arg}
        />
      </span>
      {#if isOperation}
        <AutofillArgument {help} label={`${name}: ${arg}`} onfill={(text) => onchange(index, text)} />
      {:else if help.variables.length}
        <Menu
          plain
          label={t('PARAM_MassEdit_AutoFill_Defined_Variables')}
          items={() => [{ heading: t('PARAM_MassEdit_AutoFill_Defined_Variables') }, ...variables(index)]}
        >
          $
        </Menu>
      {/if}
    </span>
  {/each}
</div>

<style>
  .entry {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem 0.4rem;
    padding: 0.1rem 0;
  }

  .arg {
    display: flex;
    flex: 1 1 9rem;
    gap: 0.2rem;
    min-width: 0;
  }

  .field {
    display: flex;
    flex: 1;
    min-width: 0;
  }
</style>
