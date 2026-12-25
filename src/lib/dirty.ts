export type SectionId =
  | 'pages'
  | 'buttons'
  | 'planner'
  | 'devices'
  | 'audio'
  | 'webcam'
  | 'microphone'
  | 'plugins'
  | 'general'

/** What a section offers to the top bar; without `save`/`revert` it shows no buttons. */
export interface SectionActions {
  dirty: boolean
  save?: () => void
  revert?: () => void
  saving?: boolean
}

export interface Section {
  id: SectionId
  label: string
  description: string
}

/** Sidebar order, with the heading text of each section. See `visibleSections` in plugins.ts. */
export const SECTIONS: Section[] = [
  { id: 'pages', label: 'Pages', description: 'Arrange the widget pages your phone shows.' },
  {
    id: 'buttons',
    label: 'Buttons',
    description: 'Design the buttons of your deck and choose what each one does.',
  },
  {
    id: 'planner',
    label: 'Planner',
    description: 'Your to-do list, the weather city and the reminders sent to your phone.',
  },
  {
    id: 'devices',
    label: 'Devices',
    description: 'Pair phones with this computer and manage the ones already paired.',
  },
  {
    id: 'audio',
    label: 'Phone audio',
    description: 'Hear this computer on your phone, or in a browser on your network.',
  },
  {
    id: 'webcam',
    label: 'Webcam',
    description: 'Use the camera of a phone as the webcam of this computer.',
  },
  {
    id: 'microphone',
    label: 'Microphone',
    description: 'Use a phone as the microphone of this computer.',
  },
  {
    id: 'plugins',
    label: 'Plugins',
    description: 'Choose which parts of DeckStudio you use, and add more.',
  },
  { id: 'general', label: 'General', description: 'Startup, network and app information.' },
]
