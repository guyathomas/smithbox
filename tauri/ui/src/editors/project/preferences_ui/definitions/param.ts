import { projectApi, type ProjectId } from '$lib/api'
import { check, choice, named, number, type Section } from './define'

const reloadMeta = (project: ProjectId) => projectApi(project).startTask('settings/reload-param-meta').done

// The DCX readers of these games have no ZSTD or Kraken decoder. ER and Sekiro
// accept Kraken levels through 8 only (sb-gameread, GameReadProfile).
const darkSouls = ['DS1', 'DS1R', 'DS2', 'DS2S', 'DS3']

export const param: Section[] = [
  {
    title: 'PREF_Category_General',
    items: [
      named('ParamEditor_Annotation_Language', 'annotationLanguages'),
      named('ParamEditor_Import_Language', 'importLanguages'),
      check('ParamEditor_Enable_Compact_Mode'),
      check('ParamEditor_Enable_Table_Borders'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Regulation',
    items: [
      check('ParamEditor_Loose_Param_Mode_DS2', { games: ['DS2', 'DS2S'] }),
      check('ParamEditor_Row_Name_Strip_DES', { games: ['DES'] }),
      check('ParamEditor_Row_Name_Strip_DS1', { games: ['DS1', 'DS1R'] }),
      check('ParamEditor_Row_Name_Strip_DS2', { games: ['DS2', 'DS2S'] }),
      check('ParamEditor_Row_Name_Strip_BB', { games: ['BB'] }),
      check('ParamEditor_Row_Name_Strip_DS3', { games: ['DS3'] }),
      check('ParamEditor_Row_Name_Strip_SDT', { games: ['SDT'] }),
      check('ParamEditor_Row_Name_Strip_ER', { games: ['ER'] }),
      check('ParamEditor_Row_Name_Strip_AC6', {
        title: 'PREF_ParamEditor_Row_Name_Strip_AC6',
        tip: 'PREF_ParamEditor_Row_Name_Strip_AC6_TT',
        games: ['AC6'],
      }),
      check('ParamEditor_Row_Name_Strip_NR', { games: ['NR'] }),
      check('ParamEditor_Repack_Loose_Params_DS2', { games: ['DS2', 'DS2S'] }),
      check('ParamEditor_Stripped_Row_Name_Load_DES', { games: ['DES'] }),
      check('ParamEditor_Stripped_Row_Name_Load_DS1', { games: ['DS1', 'DS1R'] }),
      check('ParamEditor_Stripped_Row_Name_Load_DS2', { games: ['DS2', 'DS2S'] }),
      check('ParamEditor_Stripped_Row_Name_Load_BB', { games: ['BB'] }),
      check('ParamEditor_Stripped_Row_Name_Load_DS3', { games: ['DS3'] }),
      check('ParamEditor_Stripped_Row_Name_Load_SDT', { games: ['SDT'] }),
      check('ParamEditor_Stripped_Row_Name_Load_ER', { games: ['ER'] }),
      check('ParamEditor_Stripped_Row_Name_Load_AC6', { games: ['AC6'] }),
      check('ParamEditor_Stripped_Row_Name_Load_NR', { games: ['NR'] }),
      check('ParamEditor_Loose_Param_Mode_DS3', { games: ['DS3'] }),
      choice('ParamEditor_CompressionOverride', [
        'Default',
        'None',
        'ZLIB',
        'DCP-EDGE',
        'DCP-DEFLATE',
        { text: 'ZSTD [ER:SOTE]', unavailableIn: darkSouls },
        'EDGE [DES]',
        'DEFLATE (10000.24.9) [DS1/DS2]',
        'DEFLATE (10000.44.9) [BB/DS3]',
        'DEFLATE (11000.44.8) [DS3]',
        'DEFLATE (11000.44.9) [SDT]',
        'DEFLATE (11000.44.9.15) [ER]',
        { text: 'KRAK', unavailableIn: darkSouls },
        { text: 'KRAK-MAX', unavailableIn: [...darkSouls, 'ER', 'SDT'] },
      ]),
      check('Project_Enable_Comprehensive_Backups', { title: 'PREF_Project_Enable_Timestamp_Backup_Saves' }),
      check('ParamEditor_Upgrader_Keep_Regulation_Snapshots'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Param_List',
    items: [check('ParamEditor_Param_List_Pinned_Stay_Visible'), check('ParamEditor_Param_List_Sort_Alphabetically')],
  },
  {
    title: 'PREF_Category_ParamEditor_Row_List',
    items: [
      check('ParamEditor_Row_List_Pinned_Stay_Visible'),
      check('ParamEditor_Row_List_Enable_Line_Wrapping'),
      check('ParamEditor_Row_List_Enable_Row_Grouping'),
      check('ParamEditor_Row_List_Row_FMG_Prefer_Base'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Field_List',
    items: [
      choice('ParamEditor_FieldNameMode', [
        'PARAM_ENUM_Field_Name_Mode_Source',
        'PARAM_ENUM_Field_Name_Mode_Community',
        'PARAM_ENUM_Field_Name_Mode_Source_Community',
        'PARAM_ENUM_Field_Name_Mode_Community_Source',
      ]),
      check('ParamEditor_Field_List_Pinned_Stay_Visible'),
      check('ParamEditor_Field_List_Allow_Rearrangement'),
      check('ParamEditor_Field_List_Display_Color_Picker'),
      check('ParamEditor_Field_List_Display_Graph'),
      check('ParamEditor_Field_List_Display_Map_Link'),
      check('ParamEditor_Field_List_Display_Model_Link'),
      check('ParamEditor_Field_List_Display_Decorators'),
      check('ParamEditor_Field_List_Display_References'),
      check('ParamEditor_Field_List_Display_Enums'),
      check('ParamEditor_Field_List_Display_Field_Attributes'),
      check('ParamEditor_Field_List_Display_Icon_Preview'),
      number('ParamEditor_Field_List_Icon_Preview_Scale', { min: 0.1, max: 10, step: 0.1 }),
      choice('ParamEditor_Field_List_Tooltip_Mode', [
        'PARAM_ENUM_Param_Tooltip_Mode_Click',
        'PARAM_ENUM_Param_Tooltip_Mode_Hover',
      ]),
      check('ParamEditor_Field_List_GroupReference_DisplayCommunityName'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Field_Input',
    items: [
      check('ParamEditor_Field_Input_Display_Traditional_Percentage'),
      check('ParamEditor_Field_Input_Clamp_Out_Of_Range'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Row_Context_Menu',
    items: [
      check('ParamEditor_Row_Context_Display_Row_Name_Input'),
      check('ParamEditor_Row_Context_Display_Shortcut_Tools'),
      check('ParamEditor_Row_Context_Display_Pin_Options'),
      check('ParamEditor_Row_Context_Display_Comparison_Options'),
      check('ParamEditor_Row_Context_Display_Reverse_Lookup'),
      check('ParamEditor_Row_Context_Display_Proliferate_Name'),
      check('ParamEditor_Row_Context_Display_Inherit_Name'),
      check('ParamEditor_Row_Context_Display_Row_Name_Tools'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Field_Context_Menu',
    items: [
      check('ParamEditor_Field_Context_Display_Field_Name'),
      check('ParamEditor_Field_Context_Display_Field_Description'),
      check('ParamEditor_Field_Context_Display_Field_Attributes'),
      check('ParamEditor_Field_Context_Display_Pin_Options'),
      check('ParamEditor_Field_Context_Display_Comparison_Options'),
      check('ParamEditor_Field_Context_Display_Field_Value_Distribution'),
      check('ParamEditor_Field_Context_Display_Searchbar_Options'),
      check('ParamEditor_Field_Context_Display_References'),
      check('ParamEditor_Field_Context_Display_Reference_Search'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Mass_Edit',
    items: [check('ParamEditor_Show_Advanced_Mass_Edit_Commands')],
  },
  {
    title: 'PREF_Category_ParamEditor_Param_Reloader',
    items: [
      check('ParamReloader_Use_Latest_Offset', { games: ['DS1', 'DS1R', 'DS2S', 'DS3', 'SDT', 'ER', 'AC6', 'NR'] }),
      choice('ParamReloader_Current_Offsets', 'reloaderVersions', {
        games: ['DS1', 'DS1R', 'DS2S', 'DS3', 'SDT', 'ER', 'AC6', 'NR'],
      }),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Metadata',
    items: [
      check('Param_Editor_Enable_Param_Meta_Override', { after: reloadMeta }),
      check('Param_Editor_Enable_Param_Enum_Addition'),
      check('Param_Editor_Enable_Param_Enum_Override'),
      check('Param_Editor_Enable_Param_Category_Addition'),
      check('Param_Editor_Enable_Param_Category_Override'),
      check('Param_Editor_Enable_Param_Commutativity_Group_Addition'),
      check('Param_Editor_Enable_Param_Commutativity_Group_Override'),
      check('Param_Editor_Enable_Param_Field_Reference_Group_Addition'),
      check('Param_Editor_Enable_Param_Field_Reference_Group_Override'),
      check('Param_Editor_Enable_Field_Layout_Addition'),
      check('Param_Editor_Enable_Param_Field_Layout_Override'),
      check('Param_Editor_Enable_Icon_Configuration_Addition'),
      check('Param_Editor_Enable_Icon_Configuration_Override'),
      check('Param_Editor_Enable_Graph_Annotation_Addition'),
      check('Param_Editor_Enable_Graph_Annotation_Override'),
    ],
  },
  {
    title: 'PREF_Category_ParamEditor_Field_Layouts',
    items: [
      check('ParamEditor_Field_List_Enable_Field_Layout_Category_Names'),
      check('ParamEditor_Field_List_Enable_Field_Layout_Chance_Hints'),
      choice('ParamEditor_Field_List_Field_Layout_Display_Type', [
        'PARAM_ENUM_Field_Layout_Mode_Collapsible',
        'PARAM_ENUM_Field_Layout_Mode_Simple',
        'PARAM_ENUM_Field_Layout_Mode_Separator',
      ]),
      choice('ParamEditor_Field_List_Unsorted_Field_Placement', [
        'PARAM_ENUM_Field_Layout_Placement_Unsorted_Top',
        'PARAM_ENUM_Field_Layout_Placement_Unsorted_Bottom',
      ]),
    ],
  },
]
