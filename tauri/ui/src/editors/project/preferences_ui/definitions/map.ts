import { check, text, type Section } from './define'

export const map: Section[] = [
  {
    title: 'PREF_Category_MapEditor_General',
    items: [
      check('MapEditor_SkipHavokLoad', { games: ['ER', 'NR', 'DB_NT', 'DB'] }),
      check('MapEditor_IgnoreSaveExceptions'),
    ],
  },
  {
    title: 'PREF_Category_MapEditor_Map_List',
    items: [check('MapEditor_Map_List_Enable_Load_on_Double_Click'), check('MapEditor_Map_List_Display_Map_Aliases')],
  },
  {
    title: 'PREF_Category_MapEditor_Map_Contents',
    items: [
      check('MapEditor_Map_Contents_Display_Character_Aliases'),
      check('MapEditor_Map_Contents_Display_Asset_Aliases'),
      check('MapEditor_Map_Contents_Display_Map_Piece_Aliases'),
      check('MapEditor_Map_Contents_Display_Treasure_Aliases'),
    ],
  },
  {
    title: 'PREF_Category_MapEditor_Map_Object_Properties',
    items: [
      check('MapEditor_Properties_Enable_Referenced_Rename'),
      check('MapEditor_Properties_Display_Property_Attributes'),
    ],
  },
  {
    title: 'PREF_Category_MapEditor_Additional_Property_Information',
    items: [
      check('MapEditor_Properties_Display_Additional_Information_at_Top'),
      check('MapEditor_Properties_Display_Behavior_Information'),
      check('MapEditor_Properties_Display_Reference_Information'),
      check('MapEditor_Properties_Display_Reference_Name'),
      check('MapEditor_Properties_Display_Reference_Entity_ID'),
      check('MapEditor_Properties_Display_Reference_Alias'),
    ],
  },
  {
    title: 'PREF_Category_MapEditor_Character_Substitution',
    items: [
      check('MapEditor_Enable_Character_Substitution'),
      text('MapEditor_Character_Substitution_ID'),
      check('MapEditor_Enable_Character_Composition'),
    ],
  },
  {
    title: 'PREF_Category_MapEditor_Model_Selector',
    items: [
      check('MapEditor_Model_Selector_Display_Aliases'),
      check('MapEditor_Model_Selector_Display_Tags'),
      check('MapEditor_Model_Selector_Display_Low_Detail_Entries'),
    ],
  },
  {
    title: 'PREF_Category_MapEditor_Selection_Groups',
    items: [
      check('MapEditor_Selection_Group_Enable_Shortcuts'),
      check('MapEditor_Selection_Group_Frame_Selection_On_Use'),
      check('MapEditor_Selection_Group_Enable_Quick_Creation'),
      check('MapEditor_Selection_Group_Confirm_Delete'),
      check('MapEditor_Selection_Group_Show_Keybind'),
      check('MapEditor_Selection_Group_Show_Tags'),
    ],
  },
]
