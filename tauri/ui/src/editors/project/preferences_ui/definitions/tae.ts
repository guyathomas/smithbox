import { number, type Section } from './define'

export const tae: Section[] = [
  {
    title: 'PREF_Category_TimeActEditor_Event_Graph',
    items: [number('TimeActEditor_Graph_Frame_Width', { min: 1, max: 100, step: 0.5 })],
  },
  {
    title: 'PREF_Category_TimeActEditor_Event_Display',
    items: [number('TimeActEditor_Event_Marker_Size', { min: 0.1, max: 10, step: 0.05 })],
  },
]
