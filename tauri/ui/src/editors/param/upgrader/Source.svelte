<!-- Which regulation: that of the game, a copy that was kept, or a file. -->
<script lang="ts">
  import { platform, type Choice } from '$lib/api'
  import { Button, Select, t } from '$lib/kit'
  import { report } from '$lib/shell'

  interface Props {
    label: string
    options: Choice[]
    /** `File` asks for a file. */
    choice: string
    file: string
  }

  let { label, options, choice = $bindable(), file = $bindable() }: Props = $props()

  async function select() {
    try {
      const path = await platform.pickFile({
        title: t('PARAM_Upgrader_Generator_Select_Regulation'),
        filters: [{ name: 'regulation.bin', extensions: ['bin'] }],
        place: 'param-regulation',
      })
      if (path) file = path
    } catch (error) {
      report(error)
    }
  }
</script>

<div class="source">
  <span class="label">{label}</span>
  <div class="choice">
    <Select {label} value={choice} {options} onselect={(value) => (choice = value)} />
  </div>
  {#if choice === 'File'}
    <Button onclick={() => void select()}>{t('DIALOG_Select')}</Button>
    <span class="kit-selectable file">{file || t('PARAM_Upgrader_Generator_No_File')}</span>
  {/if}
</div>

<style>
  .source {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
  }

  .label {
    min-width: 3.5rem;
  }

  .choice {
    flex: 0 1 18rem;
    min-width: 0;
  }

  .file {
    flex: 1 0 100%;
    overflow-wrap: anywhere;
  }
</style>
