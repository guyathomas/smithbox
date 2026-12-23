<script lang="ts">
  import type { PartProps } from '..'

  let { data, row, cell, place, edit }: PartProps = $props()
</script>

<button onclick={() => void edit(['custom'], place)}>
  {(data as { word: string }).word}
  {row.name}
  {cell.text[0]}
</button>
