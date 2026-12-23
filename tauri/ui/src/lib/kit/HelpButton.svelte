<!-- A question mark that opens the description of a feature and how to use it. -->
<script lang="ts">
  import { t } from './backend.svelte'
  import IconButton from './IconButton.svelte'
  import Popup from './Popup.svelte'

  let { title, texts }: { title: string; texts: string[] } = $props()

  let open = $state(false)
  let button = $state<HTMLButtonElement>()
</script>

<IconButton
  plain
  icon="QuestionCircle"
  label={t('EDITOR_Help_Button_TT')}
  bind:element={button}
  aria-expanded={open}
  onclick={() => (open = !open)}
/>
<Popup bind:open anchor={button} role="dialog" aria-label={title}>
  <div class="help">
    <strong>{title}</strong>
    {#each texts as text, index (index)}<p class="kit-selectable">{text}</p>{/each}
  </div>
</Popup>

<style>
  .help {
    width: 34rem;
    max-width: calc(100vw - 2rem);
    max-height: 37rem;
    padding: 0.6rem 0.8rem;
    overflow: auto;
  }

  strong {
    color: var(--ImGui_Benefit_Text_Color);
    font-weight: 600;
  }

  p {
    margin: 0.6rem 0 0;
    white-space: pre-line;
  }
</style>
