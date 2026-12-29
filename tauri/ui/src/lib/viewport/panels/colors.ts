/** These values can change on existing proxies, including during animation.
 * Opacity and the hit-filter table may require a different collision pipeline. */
export const collisionColor = (key: string) =>
  key === 'Viewport_Collision_Color' ||
  key === 'Viewport_High_Collision_Color' ||
  key === 'Viewport_FallProtection_Collision_Color' ||
  key === 'Viewport_Connect_Collision_Color'

const wireAlpha = 'GFX_Renderable_Default_Wireframe_Alpha'

export const rigColor = (key: string) =>
  key === wireAlpha || /^Viewport_(Bone_Marker|Dummy_Polygon)_(Base|Highlight)_Color$/.test(key)

export const mapColor = (key: string) =>
  collisionColor(key) ||
  key === wireAlpha ||
  key === 'Viewport_Region_Selection_Fill_Alpha' ||
  key.startsWith('GFX_Renderable_LightProbeSphere_') ||
  /^Viewport_(.+_Region|.+_Light|Auto_Invade_Marker|Level_Connector_Marker|MultiPlayer_Wall|Map_Limit_Wall|Fog_Volume)_(Base|Highlight)_Color$/.test(
    key,
  )
