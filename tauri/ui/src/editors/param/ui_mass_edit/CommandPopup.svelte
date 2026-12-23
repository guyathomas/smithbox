<!-- The command palette without its panel (`MassEditPopupMenu.DisplayMassEditMenu`). A press elsewhere closes it; what was
     written stays. -->
<script lang="ts">
  import { onMount, tick } from 'svelte'
  import { onEvent, type ProjectApi } from '$lib/api'
  import { Button, Popup, t } from '$lib/kit'
  import ScriptInput from './ScriptInput.svelte'
  import ScriptOutput from './ScriptOutput.svelte'
  import { pageOf } from './state.svelte'

  interface Props {
    api: ProjectApi
    view: number
    /** Opens the autofill menu as well, with what a command begins with or nothing. */
    autofill?: string
    onclose: () => void
  }

  let { api, view, autofill, onclose }: Props = $props()

  const page = $derived(pageOf(api.id, view))
  const busy = $derived(page.running && t('PARAM_MassEdit_Running'))

  let open = $state(true)
  let input = $state<ReturnType<typeof ScriptInput>>()
  onMount(async () => {
    await tick()
    input?.focus()
    if (autofill !== undefined) input?.autofill(autofill)
  })

  $effect(() =>
    onEvent('projects-changed', ({ open }) => {
      if (!open.some(({ id }) => id === api.id)) onclose()
    }),
  )

  /** In rem. */
  const WIDTH = 36
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize) || 14
  const left = Math.max(0, (window.innerWidth - WIDTH * rem) / 2)
  const top = window.innerHeight / 5
</script>

<Popup
  bind:open
  anchor={{ left, right: left, top, bottom: top }}
  role="dialog"
  aria-label={t('PARAM_MassEdit_Header')}
  {onclose}
>
  <div class="popup" style:width="min({WIDTH}rem, 95vw)">
    <h2>{t('PARAM_MassEdit_Header')}</h2>
    <ScriptInput
      bind:this={input}
      {api}
      {page}
      title={t('PARAM_MassEdit_Menu_Input')}
      tip={t('PARAM_MassEdit_Menu_Input_TT')}
    />
    <div class="buttons">
      <Button
        primary
        disabled={busy}
        tip={t('PARAM_MassEdit_Action_Submit_TT')}
        onclick={() => page.run(api, view, 'apply')}
      >
        {t('PARAM_MassEdit_Action_Submit')}
      </Button>
      <Button
        disabled={busy}
        tip={t('PARAM_MassEdit_Action_Preview_Script_TT')}
        onclick={() => page.run(api, view, 'preview')}
      >
        {t('PARAM_MassEdit_Action_Preview_Script')}
      </Button>
    </div>
    <ScriptOutput {page} tip={t('PARAM_MassEdit_Header_Output_TT')} />
  </div>
</Popup>

<style>
  .popup {
    padding: 0.4rem;
  }

  h2 {
    margin: 0 0.5rem 0.3rem;
    font-size: 1rem;
  }

  .buttons {
    display: flex;
    gap: 0.3rem;
    padding: 0 0.5rem 0.4rem;
  }
</style>
