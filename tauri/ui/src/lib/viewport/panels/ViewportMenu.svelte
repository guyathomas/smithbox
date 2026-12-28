<!-- The bar over a viewport: its menu, the editor's own buttons, the render mode and the controls. C#: ViewportMenu. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import { IconButton, Menu, Popup, t, type MenuItem } from '$lib/kit'
  import type { LiveSettings } from '$lib/settings'
  import { keyText } from '$lib/shell'
  import type { ViewportInfo } from '../../../bindings/sb-render/viewport_ui'
  import type { KeybindId } from '../../../bindings/sb-settings/settings'
  import type { LiveCamera } from './commands.svelte'
  import type { CheckKey, NumberKey } from './keys'
  import { MODES, ORIGINS, RENDER_MODES, SPACES, TEXTURE_MODES, type EditorMenus } from './menus'
  import SettingColor from './SettingColor.svelte'
  import SettingNumber from './SettingNumber.svelte'

  interface Props {
    info: ViewportInfo
    settings: LiveSettings
    camera: LiveCamera
    menus?: EditorMenus
    /** The buttons for what the editor shows, C#: `QuickActionBar`. */
    quick?: Snippet
  }

  const { info, settings, camera, menus = {}, quick }: Props = $props()

  const isGame = $derived(settings.value?.Viewport_Render_Mode === 1)
  let hint = $state(false)
  let hintButton = $state<HTMLButtonElement>()

  function check(name: CheckKey, text: string, disabled = false): MenuItem {
    const checked = settings.value![name]
    return {
      label: t(text),
      tip: t(`${text}_TT`),
      checked,
      disabled,
      onselect: () => settings.change({ [name]: !checked }),
    }
  }

  /** One of a few, stored as its place in the list. */
  function choices(name: NumberKey, texts: readonly string[], keys: readonly KeybindId[] = []): MenuItem[] {
    return texts.map((text, at) => ({
      label: t(text),
      tip: t(`${text}_TT`),
      shortcut: keys.length ? keyText(keys[at] ?? keys[0]!) : undefined,
      checked: settings.value![name] === at,
      onselect: () => settings.change({ [name]: at }),
    }))
  }

  const under = (text: string, items: MenuItem[]): MenuItem => ({ label: t(text), items })

  function overlay(): MenuItem[] {
    const bar = 'VIEWPORT_Menubar_Toggle'
    const items = [
      check('Viewport_DisplayControls', `${bar}_Controls`),
      check('Viewport_Display_Profiling', `${bar}_Profiling`),
    ]
    if (info.editor !== 'map') return items
    return [
      ...items,
      check('Viewport_DisplayActiveMap', `${bar}_Active_Map`),
      check('DisplayPlacementOrb', `${bar}_Placement_Orb`),
      check('Viewport_DisplayTranslationIncrement', `${bar}_Translation_Increment`),
      check('Viewport_DisplayRotationIncrement', `${bar}_Rotation_Increment`),
      check('QuickView_DisplayTooltip', `${bar}_Viewport_Tooltip`),
      check('DisplayCompass', `${bar}_Compass`),
    ]
  }

  function gizmos(): MenuItem[] {
    const [head, action] = ['VIEWPORT_Gizmo_Menu_Header', 'VIEWPORT_Gizmo_Menu_Action']
    return [
      check('Viewport_Render_Gizmos', `${action}_Display`),
      under(
        `${head}_Mode`,
        choices(
          'Viewport_Gizmo_Mode',
          MODES.map((mode) => `${action}_${mode}`),
          ['Cycle_Gizmo_Translation_Mode', 'Cycle_Gizmo_Rotation_Mode', 'Cycle_Gizmo_Scale_Mode'],
        ),
      ),
      under(
        `${head}_Space`,
        choices(
          'Viewport_Gizmo_Space',
          SPACES.map((space) => `${action}_Space_${space}`),
          ['Cycle_Gizmo_Space_Mode'],
        ),
      ),
      under(
        `${head}_Origin`,
        choices(
          'Viewport_Gizmo_Origin',
          ORIGINS.map((origin) => `${action}_Origin_${origin}`),
          ['Cycle_Gizmo_Origin_Mode'],
        ),
      ),
      under(`${head}_Appearance`, [{ fields: gizmoSize }]),
      under(`${head}_Snapping`, [{ fields: gizmoStep }]),
    ]
  }

  function rendering(): MenuItem[] {
    const [head, action] = ['VIEWPORT_Menubar_Header_Rendering', 'VIEWPORT_Menubar_Setting']
    const isOff = !isGame || info.mapLightsOnly
    const general = [
      check('Viewport_Enable_Rendering', `${action}_Enable_Rendering`),
      check('Viewport_Enable_Texturing', `${action}_Enable_Texturing`),
      check('Viewport_Enable_Culling', `${action}_Enable_Culling`),
      check('Viewport_Depth_Prepass', `${action}_Depth_Prepass`),
    ]
    // Why those after it can't be changed
    if (isOff) general.push({ heading: t(`${action}_${isGame ? 'Map_Lights_Only' : 'Game_Mode_Only'}`) })
    if (info.lightVolumes) general.push(check('Viewport_GI_Enable', `${action}_Enable_Global_Illumination`, isOff))
    if (info.mapLighting) general.push(check('Viewport_Map_Lighting', `${action}_Enable_Lighting`, isOff))
    general.push(check('Viewport_Shadows', `${action}_Enable_Shadows`, isOff))
    if (info.editor === 'map') general.push(check('Viewport_Enable_Model_Masks', `${action}_Enable_Model_Masks`))
    return [
      under(`${head}_General`, general),
      under(
        `${head}_RenderMode`,
        choices(
          'Viewport_Render_Mode',
          RENDER_MODES.map((mode) => `${action}_Render_Mode_${mode}`),
        ),
      ),
      under(
        `${head}_TextureMode`,
        choices(
          'Viewport_Texturing_Mode',
          TEXTURE_MODES.map((mode) => `${action}_Texturing_${mode}`),
        ),
      ),
      under(`${head}_WireframeMode`, [
        check('Viewport_Wireframe_Enable', `${action}_Wireframe`),
        check('Viewport_Wireframe_Only', `${action}_Wireframe_Only`),
        { fields: wireframe },
      ]),
    ]
  }

  function more(): MenuItem[] {
    const head = 'VIEWPORT_Menubar_Header'
    const own = menus.settings?.() ?? []
    switch (info.editor) {
      case 'map':
        return [
          ...own,
          under(`${head}_Placement_Orb`, [{ fields: orb }]),
          under(`${head}_Compass`, [{ fields: compass }]),
        ]
      case 'model':
      case 'timeact':
        return [
          ...own,
          under(`${head}_Viewport_Refresh`, [
            check('ModelEditor_Viewport_Live_Preview', 'MODEL_Editor_Viewport_Live_Preview'),
          ]),
          under(`${head}_Display_Nodes`, [{ fields: nodes }]),
        ]
      default:
        return own
    }
  }

  function items(): MenuItem[] {
    if (!settings.value) return []
    const inSettings = more()
    return [
      ...(menus.first?.() ?? []),
      under('VIEWPORT_Menubar_Header_Overlay', overlay()),
      under('VIEWPORT_Menubar_Header_Gizmos', gizmos()),
      ...(menus.filters?.() ?? []),
      under('VIEWPORT_Menubar_Header_Rendering', rendering()),
      ...(inSettings.length ? [under('VIEWPORT_Menubar_Header_Settings', inSettings)] : []),
    ]
  }
</script>

{#snippet gizmoSize()}
  <SettingNumber
    {settings}
    name="Viewport_Gizmo_Size_Distance_Scale"
    text="VIEWPORT_Gizmo_Menu_Input_Size"
    range={{ min: 0.01, max: 5, relative: true }}
  />
{/snippet}

{#snippet gizmoStep()}
  <SettingNumber
    {settings}
    name="Viewport_Gizmo_Snap_Rotation_Step"
    text="VIEWPORT_Gizmo_Menu_Input_Snap_Rotation_Step"
    range={{ min: 0, max: 90, step: 0.5 }}
  />
{/snippet}

{#snippet wireframe()}
  <SettingColor {settings} name="Viewport_Wireframe_Line_Color" text="VIEWPORT_Menubar_Setting_Wireframe_Color" />
  <SettingNumber
    {settings}
    name="Viewport_Wireframe_Line_Opacity"
    text="VIEWPORT_Menubar_Setting_Wireframe_Opacity"
    range={{ min: 0, max: 1, step: 0.01 }}
  />
  <SettingNumber
    {settings}
    name="Viewport_Wireframe_Line_Width"
    text="VIEWPORT_Menubar_Setting_Wireframe_Width"
    range={{ min: 0.5, max: 8, step: 0.05 }}
  />
{/snippet}

{#snippet orb()}
  <SettingNumber
    {settings}
    name="PlacementOrb_Distance"
    text="VIEWPORT_Menubar_Setting_Orb_Distance"
    range={{ min: 1, max: 100, step: 0.1 }}
  />
{/snippet}

{#snippet compass()}
  <SettingNumber
    {settings}
    name="CompassSize"
    text="VIEWPORT_Menubar_Setting_Compass_Size"
    range={{ min: 16, max: 512, perUnit: 1 }}
  />
  <SettingNumber
    {settings}
    name="CompassNorthOffset"
    text="VIEWPORT_Menubar_Setting_Compass_North_Offset"
    range={{ min: -360, max: 360, step: 0.1 }}
  />
{/snippet}

<!-- The models of dummies and nodes are made again for each size -->
{#snippet nodes()}
  <SettingNumber
    {settings}
    late
    name="DummyMeshSize"
    text="VIEWPORT_Menubar_Setting_Dummy_Size"
    range={{ min: 0.0001, max: 1, relative: true }}
  />
  <SettingNumber
    {settings}
    late
    name="NodeMeshSize"
    text="VIEWPORT_Menubar_Setting_Node_Size"
    range={{ min: 0.0001, max: 1, relative: true }}
  />
  <SettingNumber
    {settings}
    name="ModelEditor_LabelScale"
    text="VIEWPORT_Menubar_Setting_Label_Scale"
    range={{ min: 0.25, max: 5, step: 0.05 }}
  />
{/snippet}

<div class="bar">
  <Menu {items} icon="Cogs" plain label={t('VIEWPORT_Menubar_Header_Settings')} />
  {#if quick}
    <span class="line"></span>
    {@render quick()}
  {/if}
  <span class="line"></span>
  <IconButton
    plain
    icon={isGame ? 'Globe' : 'PuzzlePiece'}
    label={t(`VIEWPORT_Menubar_Setting_Render_Mode_${isGame ? 'Game' : 'Editor'}`)}
    tip={t(`VIEWPORT_Menubar_Setting_Render_Mode_${isGame ? 'Game' : 'Editor'}_TT`)}
    disabled={!settings.value}
    onclick={() => settings.change({ Viewport_Render_Mode: isGame ? 0 : 1 })}
  />
  <span class="line"></span>
  <IconButton
    bind:element={hintButton}
    plain
    icon="QuestionCircle"
    label={t('VIEWPORT_Menubar_Toggle_Controls')}
    aria-expanded={hint}
    onkeydown={(event) => {
      if (hint && event.key === 'Escape') {
        event.preventDefault()
        event.stopPropagation()
        hint = false
      }
    }}
    onclick={() => (hint = !hint)}
  />
  <Popup bind:open={hint} anchor={hintButton} role="note" aria-label={t('VIEWPORT_Menubar_Toggle_Controls')}>
    <p>
      {t(
        camera.value && camera.value.mode !== 'Perspective'
          ? 'VIEWPORT_Overlay_OrthoOblique_Controls'
          : 'VIEWPORT_Overlay_Perspective_Controls',
      )}
    </p>
  </Popup>
</div>

<style>
  .bar {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.2rem;
    padding: 0.15rem 0.3rem;
    background: var(--ImGui_MenuBarBg);
  }

  .line {
    width: 1px;
    height: 1.2rem;
    margin: 0 0.2rem;
    background: var(--kit-line);
  }

  p {
    margin: 0;
    padding: 0.5rem 0.7rem;
    white-space: pre-line;
  }
</style>
