import type { DeckConfig, PageConfig } from '../../lib/deck'
import { namedSet, setChoices } from '../../lib/screen'
import type { Widget } from '../../lib/panel'
import Field, { inputClass } from '../ui/Field'
import Select from '../ui/Select'
import SetSize from './SetSize'

const NEW = '+'

interface Props {
  grid: Widget
  set: PageConfig
  deck: DeckConfig
  /** Names of the other pages that show the set. */
  alsoOn: string[]
  /** '' follows the home set. */
  onChoose: (setId: string) => void
  onNew: () => void
  onRename: (name: string) => void
  onSize: (rows: number, cols: number) => void
}

/** Which button set a grid shows, and the set itself. */
export default function GridSettings({
  grid,
  set,
  deck,
  alsoOn,
  onChoose,
  onNew,
  onRename,
  onSize,
}: Props) {
  return (
    <>
      <Field label="Button set">
        <Select
          className="w-full"
          value={namedSet(grid)}
          options={[...setChoices(deck, namedSet(grid)), { value: NEW, label: 'New set…' }]}
          onChange={(id) => (id === NEW ? onNew() : onChoose(id))}
        />
      </Field>
      <Field label="Name of the set">
        <input
          value={set.name}
          onChange={(e) => onRename(e.target.value)}
          className={`${inputClass} w-full`}
        />
      </Field>
      <SetSize set={set} onChange={onSize} />
      {alsoOn.length > 0 && (
        <p className="text-sm text-warn">
          Also used on: {alsoOn.join(', ')}. What you change here changes there too.
        </p>
      )}
    </>
  )
}
