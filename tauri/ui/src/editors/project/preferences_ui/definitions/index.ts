import type { Page } from './define'
import { gparam } from './gparam'
import { interface_ } from './interface'
import { map } from './map'
import { param } from './param'
import { project } from './project'
import { system } from './system'
import { tae } from './tae'
import { text } from './text'
import { texture } from './texture'
import { viewport } from './viewport'

/** The tabs of the page. The Model and the Material Editor have no settings here in the C# program either. */
export const pages: Page[] = [
  { id: 'system', title: 'PREF_Tab_System', sections: system },
  { id: 'project', title: 'PREF_Tab_Project', sections: project },
  { id: 'interface', title: 'PREF_Tab_Interface', sections: interface_ },
  { id: 'viewport', title: 'PREF_Tab_Viewport', sections: viewport },
  { id: 'map', title: 'PREF_Tab_Map_Editor', editor: 'map', sections: map },
  { id: 'param', title: 'PREF_Tab_Param_Editor', editor: 'param', sections: param },
  { id: 'text', title: 'PREF_Tab_Text_Editor', editor: 'text', sections: text },
  { id: 'gparam', title: 'PREF_Tab_Graphics_Param_Editor', editor: 'gparam', sections: gparam },
  { id: 'texture', title: 'PREF_Tab_Texture_Viewer', editor: 'texture', sections: texture },
  { id: 'tae', title: 'PREF_Tab_Time_Act_Editor', editor: 'tae', sections: tae },
]
