<!-- The grids of an editor's viewport. A section of its tools. C#: ViewportGridTool. -->
<script lang="ts">
  import { callApp, resource } from '$lib/api'
  import { Button, Checkbox, ColorField, ErrorPanel, Icon, RangeField, t, tooltip } from '$lib/kit'
  import { changesSettings, liveSettings } from '$lib/settings'
  import type { ViewportId } from '../../../bindings/sb-render/presenter'
  import type { GridChange, GridKind } from '../../../bindings/sb-render/viewport_ui'
  import { changes } from './commands.svelte'
  import Part from './Part.svelte'
  import SettingCheck from './SettingCheck.svelte'
  import SettingNumber from './SettingNumber.svelte'

  interface Props {
    viewport: ViewportId
  }

  const { viewport }: Props = $props()

  const settings = liveSettings()
  const isOther = changes(() => viewport, 'Grids')
  const answer = resource(() => callApp('viewport/grids', viewport), {
    outdated: (event) => isOther(event) || changesSettings(event),
  })

  const set = (grid: GridKind, change: GridChange) => callApp('viewport/set-grid', { viewport, grid, change })
  const name = (grid: GridKind) => t(`VIEWPORT_GridConfig_${grid}_Grid_Header`)
  const list = (values: number[], digits: number) => values.map((value) => Number(value.toFixed(digits))).join(', ')

  const actions = [
    ['moveToSelection', 'Move_Grid_To_Selection'],
    ['alignToSelection', 'Align_Grid_To_Selection'],
    ['resetPosition', 'Reset_Grid_Position'],
    ['resetRotation', 'Reset_Grid_Rotation'],
  ] as const
</script>

{#if answer.error}<ErrorPanel error={answer.error} />{/if}
{#if answer.value}
  {const { current, moving, grids } = $derived(answer.value)}
  {const grid = $derived(grids.find((one) => one.grid === current)!)}
  <div class="panel">
    <Part title={t('VIEWPORT_GridConfig_Grids_Header')} tip={t('VIEWPORT_GridConfig_Grids_Header_TT')}>
      <div class="grids">
        {#each grids as one (one.grid)}
          {const isCurrent = $derived(one.grid === current)}
          <div class={['grid', { current: isCurrent }]}>
            <Checkbox
              checked={one.visible}
              label="{name(one.grid)}: {t('VIEWPORT_GridConfig_Selector_Visible_TT')}"
              tip={t('VIEWPORT_GridConfig_Selector_Visible_TT')}
              onchange={(on) => set(one.grid, { kind: 'visible', on })}
            />
            <button
              type="button"
              aria-pressed={isCurrent}
              onclick={() => set(one.grid, { kind: 'select' })}
              {@attach tooltip(t('VIEWPORT_GridConfig_Selector_Grid_TT'))}
            >
              {name(one.grid)}
            </button>
            {#if isCurrent && moving}
              {const text = $derived(t('VIEWPORT_GridConfig_Selector_Moving_TT'))}
              <span role="img" aria-label={text} {@attach tooltip(text)}><Icon name="Arrows" /></span>
            {:else if isCurrent && one.visible}
              {const text = $derived(t('VIEWPORT_GridConfig_Selector_Snap_TT'))}
              <span role="img" aria-label={text} {@attach tooltip(text)}><Icon name="Magnet" /></span>
            {/if}
          </div>
        {/each}
      </div>
    </Part>

    <Part title={name(current)} tip={t(`VIEWPORT_GridConfig_${current}_Grid_Header_TT`)}>
      <div class="buttons">
        <Button
          tip={t('VIEWPORT_GridConfig_Action_Move_Grid_TT')}
          onclick={() => set(current, { kind: 'toggleMoving' })}
        >
          {t(moving ? 'VIEWPORT_GridConfig_Action_Stop_Move_Grid' : 'VIEWPORT_GridConfig_Action_Move_Grid')}
        </Button>
        {#each actions as [kind, text] (kind)}
          <Button tip={t(`VIEWPORT_GridConfig_Action_${text}_TT`)} onclick={() => set(current, { kind })}>
            {t(`VIEWPORT_GridConfig_Action_${text}`)}
          </Button>
        {/each}
      </div>
      <div class="place">
        <span {@attach tooltip(t('VIEWPORT_GridConfig_Grid_Position_Header_TT'))}>
          {t('VIEWPORT_GridConfig_Grid_Position_Header')}: {list(grid.position, 3)}
        </span>
        <span {@attach tooltip(t('VIEWPORT_GridConfig_Grid_Rotation_Header_TT'))}>
          {t('VIEWPORT_GridConfig_Grid_Rotation_Header')}: {list(grid.rotation, 2)}
        </span>
      </div>
    </Part>

    <Part title={t('VIEWPORT_GridConfig_Color_Header')} tip={t('VIEWPORT_GridConfig_Color_Header_TT')}>
      {const [r, g, b] = $derived(grid.color)}
      <ColorField
        value={{ r, g, b, a: 1 }}
        target={current}
        label={t('VIEWPORT_GridConfig_Color_Header')}
        oncommit={({ r, g, b }, grid) => set(grid, { kind: 'color', color: [r, g, b] })}
      />
    </Part>

    <Part title={t('VIEWPORT_GridConfig_Square_Size_Header')} tip={t('VIEWPORT_GridConfig_Square_Size_Header_TT')}>
      {#key current}
        <RangeField
          value={grid.squareSize}
          range={{ min: 0.001, step: 0.1 }}
          label={t('VIEWPORT_GridConfig_Square_Size_Header')}
          onchange={(size) => set(current, { kind: 'squareSize', size })}
        />
      {/key}
    </Part>

    <Part title={t('VIEWPORT_GridConfig_Size')} tip={t('VIEWPORT_GridConfig_Size_TT')}>
      {#key current}
        <RangeField
          value={grid.squares}
          range={{ min: 1, max: 2_147_483_647, perUnit: 1 }}
          bare
          label={t('VIEWPORT_GridConfig_Size')}
          onchange={(count) => set(current, { kind: 'squares', count })}
        />
      {/key}
      <span>{t('VIEWPORT_GridConfig_Width_Label', String(Number(grid.width.toFixed(3))))}</span>
      <Checkbox
        checked={grid.followsCamera}
        tip={t('VIEWPORT_GridConfig_Follow_Camera_TT')}
        onchange={(on) => set(current, { kind: 'followsCamera', on })}
      >
        {t('VIEWPORT_GridConfig_Follow_Camera')}
      </Checkbox>
    </Part>

    <Part title={t('VIEWPORT_GridConfig_Shared_Header')} tip={t('VIEWPORT_GridConfig_Shared_Header_TT')}>
      <SettingNumber
        {settings}
        name="Viewport_Grid_Major_Line_Interval"
        text="VIEWPORT_GridConfig_Major_Line_Interval"
        range={{ min: 0, max: 2_147_483_647, perUnit: 1 }}
      />
      <SettingCheck {settings} name="Viewport_Grid_Display_Axis_Lines" text="VIEWPORT_GridConfig_Display_Axis_Lines" />
      <SettingNumber
        {settings}
        name="Viewport_Grid_Opacity"
        text="VIEWPORT_GridConfig_Opacity"
        range={{ min: 0.05, max: 1, step: 0.01 }}
      />
      <SettingNumber
        {settings}
        name="Viewport_Grid_Hidden_Opacity"
        text="VIEWPORT_GridConfig_Hidden_Opacity"
        range={{ min: 0, max: 1, step: 0.01 }}
      />
      <SettingNumber
        {settings}
        name="Viewport_Grid_Line_Width"
        text="VIEWPORT_GridConfig_Line_Width"
        range={{ min: 0.5, max: 4, step: 0.05 }}
      />
      <SettingNumber
        {settings}
        name="Viewport_Grid_Fade_Distance"
        text="VIEWPORT_GridConfig_Fade_Distance"
        range={{ min: 0 }}
      />
    </Part>
  </div>
{/if}

<style>
  .panel {
    display: flex;
    flex-direction: column;
    gap: 0.9rem;
  }

  .grids,
  .place {
    display: flex;
    flex-direction: column;
  }

  .grid {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0 0.4rem;
  }

  .current {
    background: var(--ImGui_Selection);
  }

  .grid button {
    flex: 1;
    min-height: var(--kit-row);
    margin: 0;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: start;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem;
  }
</style>
