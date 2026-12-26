export type SectionId = 'pages' | 'buttons' | 'phones' | 'todos' | 'settings'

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
    id: 'phones',
    label: 'Phones',
    description: 'Use your phones as speaker, webcam and microphone, and add more phones.',
  },
  {
    id: 'todos',
    label: 'To-dos',
    description: 'Your to-do list, and when your computer and phones remind you.',
  },
  {
    id: 'settings',
    label: 'Settings',
    description: 'Choose which features you use and how DeckStudio works. Changes apply at once.',
  },
]
