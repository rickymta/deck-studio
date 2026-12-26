export type SectionId = 'screen' | 'phones' | 'todos' | 'settings'

/** What a section offers to the top bar; what is missing has no button there. */
export interface SectionActions {
  dirty: boolean
  save?: () => void
  revert?: () => void
  /** Null when there is nothing to undo or redo. */
  undo?: (() => void) | null
  redo?: (() => void) | null
  saving?: boolean
}

export interface Section {
  id: SectionId
  label: string
  description: string
}

/** Sidebar order, with the heading text of each section. See `visibleSections` in plugins.ts. */
export const SECTIONS: Section[] = [
  {
    id: 'screen',
    label: 'Phone screen',
    description: 'Arrange the pages, widgets and buttons that your phone shows.',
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
