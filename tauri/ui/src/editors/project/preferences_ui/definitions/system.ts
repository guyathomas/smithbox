import { t } from '$lib/kit'
import McpStatus from '../McpStatus.svelte'
import ProgramLanguage from '../ProgramLanguage.svelte'
import { under, check, number, own, path, folder, type Item, type Section } from './define'

/** `McpToolGroups.Groups`, by the names that the setting has them under. */
const groups = {
  params: 'Params',
  text: 'Text',
  maps: 'Maps',
  gparams: 'Gparams',
  timeacts: 'TimeActs',
  emevd: 'Emevd',
  esd: 'Esd',
  lua: 'Lua',
  materials: 'Materials',
  behaviors: 'Behaviors',
  textures: 'Textures',
  models: 'Models',
  views: 'Views',
  cutscenes: 'Cutscenes',
  fx: 'Fx',
  projectiles: 'Projectiles',
  havok: 'Havok',
  sounds: 'Sounds',
  animations: 'Animations',
  faces: 'Faces',
  bhv: 'Bhv',
}
const modes = ['Auto', 'On', 'Off'].map((mode) => ({ value: mode, text: `PREF_Mcp_Group_Mode_${mode}` }))

const toolGroups = Object.entries(groups).map(([group, name]): Item => ({
  title: `PREF_Mcp_Group_${name}`,
  control: {
    kind: 'choice',
    choices: modes,
    get: (settings) => {
      const mode = settings.Mcp_Tool_Groups[group]?.toLowerCase()
      return modes.find(({ value }) => value.toLowerCase() === mode)?.value ?? 'Auto'
    },
    set: (mode, settings) => {
      const { [group]: _, ...others } = settings.Mcp_Tool_Groups
      return { Mcp_Tool_Groups: mode === 'Auto' ? others : { ...others, [group]: mode } }
    },
  },
}))

export const system: Section[] = [
  {
    title: 'PREF_Category_General',
    items: [
      own('PREF_Program_Language', ProgramLanguage),
      check('System_Ignore_Read_Asserts'),
      check('System_Apply_DCX_Heuristic'),
    ],
  },
  {
    title: 'PREF_Category_Developer',
    items: [
      check('Developer_Enable_Tools'),
      path('Developer_Smithbox_Build_Folder', folder('DIALOG_Select_Directory')),
    ],
  },
  {
    title: 'PREF_Category_Loggers',
    items: [
      check('Logger_Enable_Action_Log'),
      check('Logger_Enable_Warning_Log'),
      number('Logger_Action_Fade_Time', { perUnit: 1 }),
      number('Logger_Warning_Fade_Time', { perUnit: 1 }),
      check('Logger_Enable_Color_Fade'),
      check('Logger_Enable_Log_Popups'),
      check('Logger_Enable_Scope_Logging'),
      check('Logger_Hide_File_Dictionary_Warnings'),
      check('Logger_Enable_Project_Load_Log', { note: () => t('PREF_Load_Log_Not_Used_Yet') }),
    ],
  },
  {
    title: 'PREF_Category_MCP_Server',
    items: [
      check('Mcp_Enable_Server'),
      number('Mcp_Port', { min: 1, max: 65535, perUnit: 1 }),
      check('Mcp_Allow_Edits'),
      check('Mcp_Allow_Saving'),
      check('Mcp_Allow_File_Access'),
      // Before the groups, which are many and have a heading that it would be under
      own('PREF_Mcp_Status', McpStatus),
      ...under('PREF_Mcp_Tool_Groups', toolGroups),
    ],
  },
]
