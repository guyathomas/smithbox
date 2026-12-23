<!-- A glyph of Fork Awesome. Without a label it is decoration, which a screen reader skips. -->
<script lang="ts">
  import { icons, type IconName } from './icons'

  let { name, label }: { name: IconName; label?: string } = $props()
</script>

<span class="icon" role={label ? 'img' : undefined} aria-label={label} aria-hidden={label ? undefined : 'true'}>
  {String.fromCharCode(icons[name])}
</span>

<style>
  .icon {
    display: inline-block;
    min-width: 1.15em;
    font-family: 'Fork Awesome';
    font-weight: normal;
    line-height: 1;
    text-align: center;
  }
</style>
