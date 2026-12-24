<!-- What applying the data to the selection does, or why it can't be applied. -->
<script lang="ts">
  import type { GparamTransferCheck } from '../../../bindings/ed-gparam/transfer'

  let { check }: { check: GparamTransferCheck | undefined } = $props()
</script>

{#if check}
  <p class={{ error: check.error !== null }} role="status">{check.error ?? check.description}</p>
  {#if check.warning}<p>{check.warning}</p>{/if}
{/if}

<style>
  p {
    margin: 0;
  }

  .error {
    color: var(--ImGui_Invalid_Text_Color);
  }
</style>
