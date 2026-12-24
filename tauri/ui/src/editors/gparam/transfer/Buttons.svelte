<!-- Copy and Paste over a list. -->
<script lang="ts">
  import { IconButton, t } from '$lib/kit'
  import type { GparamTransferKind } from '../../../bindings/ed-gparam/transfer'
  import type { TransferActions } from './actions.svelte'

  let { kind, act }: { kind: GparamTransferKind; act: TransferActions } = $props()
</script>

<IconButton
  icon="FilesO"
  label={t(`GPARAM_Transfer_Copy_Action_${kind}`)}
  tip={t('GPARAM_Transfer_Copy_Action_TT')}
  disabled={!act.canCopy}
  onclick={act.copy}
/>
<IconButton
  icon="Clipboard"
  label={t('GPARAM_Transfer_Paste_Action')}
  tip={act.pasteTip}
  disabled={!act.canPaste}
  onclick={act.paste}
/>
