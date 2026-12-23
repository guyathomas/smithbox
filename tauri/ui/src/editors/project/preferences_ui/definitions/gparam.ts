import { check, choice, type Section } from './define'

export const gparam: Section[] = [
  {
    title: 'PREF_Category_GparamEditor_Group_List',
    items: [check('GparamEditor_Group_List_Display_Descriptions')],
  },
  {
    title: 'PREF_Category_GparamEditor_Field_List',
    items: [check('GparamEditor_Field_List_Display_Descriptions'), check('GparamEditor_Highlight_Viewport_Fields')],
  },
  {
    title: 'PREF_Category_GparamEditor_Value_List',
    items: [check('GparamEditor_Value_List_Display_Color_Edit_V4')],
  },
  {
    title: 'PREF_Category_GparamEditor_Color_Edit',
    items: [choice('GparamEditor_Color_Edit_Mode', ['GPARAM_ENUM_RGB', 'GPARAM_ENUM_DECIMAL', 'GPARAM_ENUM_HSV'])],
  },
]
