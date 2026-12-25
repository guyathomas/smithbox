<!-- Checks files for references that lead nowhere (`BhvProblemsTool.cs`). -->
<script lang="ts">
  import { useProject } from '$lib/api'
  import { Button, Checkbox, Section, t } from '$lib/kit'
  import { toolsOf } from './state.svelte'
  import ToolPage from './ToolPage.svelte'

  const api = useProject()
  const tools = toolsOf(api.id)
  const { problems } = tools

  function start() {
    const args = { scope: problems.scope, withTae: tools.withTae }
    void problems.job.run((options) => api.startTask('bhv/check', args, options))
  }
</script>

<ToolPage
  tool={problems}
  texts="BHV_ProblemsTool"
  scopes={['File', 'Binder', 'Modified', 'All']}
  notes={tools.showNotes}
>
  <Section title={t('BHV_ProblemsTool_Options_Header')} tip={t('BHV_ProblemsTool_Options_Header_TT')}>
    <Checkbox
      checked={tools.withTae}
      onchange={(on) => void (tools.withTae = on)}
      tip={t('BHV_ProblemsTool_Check_Tae_Files_TT')}
    >
      {t('BHV_ProblemsTool_Check_Tae')}
    </Checkbox>
    <Checkbox
      checked={tools.showNotes}
      onchange={(on) => void (tools.showNotes = on)}
      tip={t('BHV_ProblemsTool_Show_Notes_TT')}
    >
      {t('BHV_ProblemsTool_Show_Notes')}
    </Checkbox>
  </Section>
  {#snippet buttons(blocked)}
    <Button primary onclick={start} disabled={blocked} tip={t('BHV_ProblemsTool_Run_TT')}>
      {t('BHV_ProblemsTool_Run')}
    </Button>
  {/snippet}
</ToolPage>
