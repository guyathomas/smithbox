<!-- A question with yes and no. From code, `confirm()` shows one and waits for the answer. -->
<script lang="ts">
  import { t } from './backend.svelte'
  import Dialog from './Dialog.svelte'

  interface Props {
    open: boolean
    title: string
    text: string
    accept?: string
    cancel?: string
    /** It destroys something, so No is what Enter chooses. */
    danger?: boolean
    /** As `onapply` of Dialog. */
    onaccept: () => unknown
    oncancel?: () => void
  }

  let { open = $bindable(), title, text, accept, cancel, danger, onaccept, oncancel }: Props = $props()
</script>

<Dialog
  bind:open
  {title}
  {danger}
  width={28}
  apply={accept ?? t('INTERFACE_Message_Box_OK')}
  cancel={cancel ?? t('INTERFACE_Message_Box_Cancel')}
  onapply={onaccept}
  {oncancel}
>
  <p>{text}</p>
</Dialog>

<style>
  p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
