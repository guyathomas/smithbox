<script lang="ts">
  import { Button, Checkbox, Section, IconButton } from '$lib/kit'
  import { c, tip, hex, type Panel } from './state.svelte'
  const { page, send }: Panel = $props()
  const report = $derived(page.report)
  const summary = $derived(page.summary)
  let expanded = $state(true)
  let inherited = $state(false)
</script>

<Section title={c('Summary_Header')} tip={tip('Summary_Header')}>
  {#if page.game === 'Nvm'}
    <p>{c('Nvm_Summary_Rooms', summary.entries, summary.files, summary.unbound)}</p>
    <p>{c('Nvm_Summary_Triangles', summary.nFaces, summary.entities)}</p>
    <p>
      {summary.mcpRooms !== null ? c('Nvm_Summary_Mcp', summary.mcpRooms, summary.hereRooms) : c('Nvm_Summary_No_Mcp')}
    </p>
    <p>
      {summary.hereEdges !== null
        ? c('Nvm_Summary_Mcg', summary.nodes, summary.edges, summary.hereEdges)
        : c('Nvm_Summary_No_Mcg')}
    </p>
  {:else if page.game === 'Ngp'}
    <p>{c('Ngp_Summary_Meshes', summary.entries, summary.models, summary.nFaces, summary.vertices)}</p>
    <p>{c('Ngp_Summary_Gates', summary.gates, summary.edges)}</p>
    <p>{c('Ngp_Summary_File', summary.ngpVersion, hex(summary.ngpIndex, 2))}</p>
  {:else}
    <p>{c('Summary_Navmeshes', summary.entries, summary.models, summary.placeholders, summary.quartered)}</p>
    <p>{c('Summary_Files', summary.files, summary.nFaces, summary.oFaces)}</p>
    <p>{c('Summary_Connectors', summary.connectors, summary.inMap)}</p>
    {#if page.roster?.hasNvc}
      <p>{c('Summary_Nvc', summary.connections, summary.crossMap)}</p>
    {/if}
    <p>{c('Summary_Uid', summary.uid == null ? '-' : hex(summary.uid), summary.nameBase)}</p>
  {/if}
  <Button primary tip={tip('Validate')} onclick={() => send({ kind: 'Check' })}>{c('Validate')}</Button>
</Section>
{#if report}
  <Section title={c('Issues_Header')} tip={tip('Issues_Header')} bind:open={expanded}>
    {#if report.stale}<p class="warn">{c('Check_Stale')}</p>{/if}
    <p>
      {report.errors || report.warnings ? c('Issues_Counts', report.errors, report.warnings) : c('Issues_None_New')}
    </p>
    {#if report.baselineError}
      <p class="warn">{c('Baseline_Failed', report.baselineError)}</p>
    {:else}
      <p>{c('Baseline_Inherited', report.inherited)}</p>
    {/if}
    <Checkbox checked={inherited} onchange={(v) => (inherited = v)} tip={tip('Show_Inherited')}>
      {c('Show_Inherited')}
    </Checkbox>
    {#if expanded && report.issues.length && (inherited || report.errors || report.warnings)}
      <div class="items">
        <table>
          <thead>
            <tr>
              <th>{c('Column_Severity')}</th>
              <th>{c('Column_File')}</th>
              <th>{c('Column_Issue')}</th>
            </tr>
          </thead>
          <tbody>
            {#each report.issues as issue, i (i)}
              {#if inherited || !issue.inherited}
                <tr class={{ small: issue.inherited }}>
                  <td class={{ warn: issue.error && !issue.inherited }}>
                    {c(issue.error ? 'Severity_Error' : 'Severity_Warning')}
                    {#if issue.inherited}
                      ({c('Severity_Inherited')}){/if}
                    {#if issue.entry !== null}
                      <IconButton
                        icon="Crosshairs"
                        label={c('Issue_Go_To_TT')}
                        disabled={report.stale}
                        onclick={() => send({ kind: 'GoTo', issue: i })}
                      />
                    {/if}
                  </td>
                  <td><p>{issue.file}</p></td>
                  <td><p>{c('Issue_' + issue.code, ...issue.args)}</p></td>
                </tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </Section>
{:else}
  <p>{c('Not_Checked')}</p>
{/if}
