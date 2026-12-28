<!-- A question with fields. The fields change a draft of the caller's; Apply alone applies it, and Enter in a field doesn't.
     Cancel, the cross and Escape close it. A press beside it does nothing, so that no draft is lost by a slip. -->
<script lang="ts">
  import { untrack, type Snippet } from 'svelte'
  import { t } from './backend.svelte'
  import Button from './Button.svelte'
  import { finishEdits } from './edit.svelte'
  import ErrorPanel from './ErrorPanel.svelte'
  import { newId } from './focus'
  import IconButton from './IconButton.svelte'

  interface Props {
    open: boolean
    title: string
    children: Snippet
    /**
     * Applies the draft. The dialog stays open while a promise runs, and when it fails or gives false; a failure is shown in
     * it. Left out: the dialog has only Close.
     */
    onapply?: () => unknown
    /** Closed without Apply. */
    oncancel?: () => void
    apply?: string
    cancel?: string
    applyTip?: string
    cancelTip?: string
    /** Why it can't be applied. */
    blocked?: string | false
    /** For Apply that destroys something: Cancel has the focus at first. */
    danger?: boolean
    /** In rem. */
    width?: number
    /** More buttons, on the left. */
    buttons?: Snippet
  }

  let {
    open = $bindable(),
    title,
    children,
    onapply,
    oncancel,
    apply,
    cancel,
    applyTip,
    cancelTip,
    blocked = false,
    danger = false,
    width = 32,
    buttons,
  }: Props = $props()

  const id = newId('dialog')
  let box = $state<HTMLDialogElement>()
  let busy = $state(false)
  let error = $state.raw<unknown>()

  $effect(() => {
    if (!open || !box) return
    const dialog = box
    const before = document.activeElement
    error = undefined
    busy = false
    dialog.showModal()
    // It is no reason to open it again
    const isDangerous = untrack(() => danger)
    // The first field, not the cross in the title
    const first =
      dialog.querySelector<HTMLElement>('[autofocus]') ??
      (isDangerous
        ? undefined
        : dialog.querySelector<HTMLElement>('.kit-dialog-body :is(input, textarea, select, button)')) ??
      dialog.querySelector<HTMLElement>(
        isDangerous ? '.kit-dialog-buttons [data-cancel]' : '.kit-dialog-buttons [data-apply]',
      )
    first?.focus()
    if (first instanceof HTMLInputElement) first.select()
    return () => {
      dialog.close()
      // The browser does it only for a dialog that is still in the page
      if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true })
    }
  })

  function dismiss() {
    // What runs can't be taken back by closing the dialog
    if (busy || !open) return
    open = false
    oncancel?.()
  }

  async function run() {
    // By keyboard or a shortcut the field may still have its edit
    finishEdits()
    if (busy || blocked) return
    error = undefined
    busy = true
    try {
      if ((await onapply?.()) !== false) open = false
    } catch (reason) {
      error = reason
    } finally {
      busy = false
    }
  }

  function key(event: KeyboardEvent) {
    // Nothing gets out to what is behind. Only what the dialog itself doesn't need
    if (event.key === 'Escape' && !event.isComposing && event.keyCode !== 229) {
      event.preventDefault()
      // It may be inside another dialog
      event.stopPropagation()
      dismiss()
    }
  }
</script>

{#if open}
  <dialog
    bind:this={box}
    class="dialog"
    style:width="{width}rem"
    aria-labelledby={id}
    tabindex="-1"
    data-focus-home
    oncancel={(event) => {
      if (event.target !== box) return
      event.preventDefault()
      dismiss()
    }}
    onclose={(event) => event.target === box && open && dismiss()}
    onkeydown={key}
  >
    <header>
      <h2 {id} class="kit-cut">{title}</h2>
      <IconButton plain icon="Times" label={t('KIT_Close')} disabled={busy} data-cancel onclick={dismiss} />
    </header>
    <div class="kit-dialog-body">{@render children()}</div>
    {#if error !== undefined}<ErrorPanel {error} />{/if}
    <footer class="kit-dialog-buttons">
      {#if buttons}<span class="more">{@render buttons()}</span>{/if}
      {#if onapply}
        <Button primary data-apply tip={applyTip} disabled={busy || blocked} onclick={run}>
          {apply ?? t('KIT_Apply')}
        </Button>
      {/if}
      <Button data-cancel tip={cancelTip} disabled={busy} onclick={dismiss}>
        {cancel ?? t(onapply ? 'INTERFACE_Message_Box_Cancel' : 'KIT_Close')}
      </Button>
    </footer>
  </dialog>
{/if}

<style>
  .dialog {
    display: flex;
    flex-direction: column;
    max-width: calc(100vw - 2rem);
    max-height: calc(100vh - 2rem);
    padding: 0;
    border: 1px solid var(--kit-line);
    outline: none;
    background: var(--ImGui_MainBg);
    color: var(--kit-text);
    box-shadow: var(--kit-shadow);
    cursor: default;
  }

  .dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }

  header {
    display: flex;
    align-items: center;
    padding: 0.2rem 0.2rem 0.2rem 0.8rem;
    background: var(--Imgui_Moveable_TitleBg_Active);
  }

  h2 {
    flex: 1;
    margin: 0;
    font-size: inherit;
    font-weight: 600;
  }

  .kit-dialog-body {
    flex: 1;
    min-height: 0;
    padding: 0.8rem;
    overflow: auto;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 0.4rem;
    padding: 0.5rem 0.8rem 0.7rem;
  }

  .more {
    display: flex;
    gap: 0.4rem;
    margin-right: auto;
  }
</style>
