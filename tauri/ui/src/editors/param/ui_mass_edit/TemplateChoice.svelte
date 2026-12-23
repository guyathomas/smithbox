<script lang="ts">
  import { Combo, t } from '$lib/kit'
  import type { Script } from '../../../bindings/ed-param/ui_mass_edit'

  interface Props {
    scripts: readonly Script[] | undefined
    chosen: Script | undefined
    onchoose: (script: Script | undefined) => void
  }

  let { scripts = [], chosen, onchoose }: Props = $props()
</script>

<!-- By place, as one of the game can have the name of one for all games -->
<Combo
  value={chosen ? String(scripts.indexOf(chosen)) : ''}
  options={scripts.map(({ name }, index) => ({ value: String(index), label: name }))}
  onselect={(index) => onchoose(scripts[Number(index)])}
  label={t('PARAM_MassEdit_Header_Templates')}
  placeholder={t('PARAM_MassEdit_No_Templates')}
  disabled={!scripts.length}
/>
