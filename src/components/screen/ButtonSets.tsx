import { useState, type ReactNode } from 'react'
import {
  isIssue,
  renamePage,
  reparentPage,
  setHome,
  type DeckConfig,
  type DeckIssue,
} from '../../lib/deck'
import {
  addSet,
  deleteRefusal,
  deleteSet,
  duplicateSet,
  homeFollowers,
  pagesShowing,
  parentChoices,
  setOf,
  setTree,
  type Screen,
} from '../../lib/screen'
import Alert from '../Alert'
import Button from '../ui/Button'
import Field, { inputClass } from '../ui/Field'
import Icon from '../ui/Icon'
import Select from '../ui/Select'

interface Props {
  screen: Screen
  /** The set that is open in the editor, selected at first. */
  open: string | null
  onCommit: (next: Screen, key?: string) => void
  /** Shows a set in the editor. */
  onOpen: (id: string) => void
}

/** Every button set with where it is used, and what can be done with it. */
export default function ButtonSets({ screen, open, onCommit, onOpen }: Props) {
  const { deck } = screen
  const [selected, setSelected] = useState(open ?? deck.home)
  const [asking, setAsking] = useState<'home' | 'delete' | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const set = setOf(deck, selected) ?? setOf(deck, deck.home)!

  const select = (id: string) => {
    setSelected(id)
    setAsking(null)
    setNotice(null)
  }
  const commitDeck = (next: DeckConfig | DeckIssue, key?: string) => {
    setAsking(null)
    setNotice(isIssue(next) ? next.message : null)
    if (!isIssue(next)) onCommit({ ...screen, deck: next }, key)
  }
  const added = ({ deck: next, id }: { deck: DeckConfig; id: string }) => {
    commitDeck(next)
    setSelected(id)
  }
  const where = (id: string) => {
    const pages = pagesShowing(screen, id)
    return pages.length > 0 ? `On ${pages.map((p) => p.name).join(', ')}` : 'Not on any page'
  }
  const refusal = deleteRefusal(screen, set.id)
  const followers = homeFollowers(screen)
  const makeHome = () => commitDeck(setHome(deck, set.id))
  const confirm = (text: ReactNode, action: string, run: () => void, danger = false) => (
    <div role="alert" className="rounded-lg border border-warn/40 bg-warn/10 p-3 text-sm">
      <p>{text}</p>
      <div className="mt-2 flex gap-2">
        <Button variant={danger ? 'danger' : 'primary'} onClick={run}>
          {action}
        </Button>
        <Button autoFocus onClick={() => setAsking(null)}>
          Cancel
        </Button>
      </div>
    </div>
  )

  return (
    <div className="space-y-4">
      <ul
        aria-label="Button sets"
        className="max-h-64 overflow-y-auto rounded-lg border border-line"
      >
        {setTree(deck).map(({ set: item, depth }) => (
          <li key={item.id}>
            <button
              type="button"
              aria-pressed={item === set}
              onClick={() => select(item.id)}
              onDoubleClick={() => onOpen(item.id)}
              style={{ paddingLeft: 12 + depth * 18 }}
              className={`flex w-full items-center gap-2 py-2 pr-3 text-left text-sm ${item === set ? 'bg-white/10' : 'hover:bg-white/5'}`}
            >
              {depth > 0 && <Icon name="folder" />}
              <span className="truncate">{item.name || item.id}</span>
              {item.id === deck.home && <Icon name="home" />}
              {item.id === deck.home && <span className="text-xs text-muted">Home set</span>}
              <span className="ml-auto max-w-[50%] truncate text-xs text-muted">
                {(depth === 0 || pagesShowing(screen, item.id).length > 0) && where(item.id)}
              </span>
            </button>
          </li>
        ))}
      </ul>
      <Button onClick={() => added(addSet(deck, 'New set'))}>New set</Button>

      <section
        aria-label={`Button set ${set.name}`}
        className="space-y-3 border-t border-line pt-4"
      >
        <Field label="Name">
          <input
            value={set.name}
            onChange={(e) => commitDeck(renamePage(deck, set.id, e.target.value), `set:${set.id}`)}
            className={`${inputClass} w-full`}
          />
        </Field>
        {set.id !== deck.home && (
          <Field label="Inside">
            <Select
              className="w-full"
              value={set.parent ?? ''}
              options={parentChoices(deck, set.id)}
              onChange={(id) => commitDeck(reparentPage(deck, set.id, id === '' ? null : id))}
            />
          </Field>
        )}
        <div className="flex flex-wrap gap-2">
          <Button variant="primary" onClick={() => onOpen(set.id)}>
            Open
          </Button>
          <Button onClick={() => added(addSet(deck, 'New folder', set.id))}>Add folder</Button>
          <Button onClick={() => added(duplicateSet(deck, set.id))}>Duplicate</Button>
          {set.parent === null && set.id !== deck.home && (
            <Button onClick={() => (followers.length > 0 ? setAsking('home') : makeHome())}>
              Make home set
            </Button>
          )}
          <Button
            variant="danger"
            disabled={refusal !== null}
            aria-describedby={refusal ? 'set-refusal' : undefined}
            onClick={() => setAsking('delete')}
          >
            Delete
          </Button>
        </div>
        {refusal && (
          <p id="set-refusal" className="text-xs text-muted">
            Cannot be deleted. {refusal}
          </p>
        )}
        <Alert message={notice} />
        {asking === 'home' &&
          confirm(
            <>
              These pages show the home set, so they will show “{set.name}” instead:{' '}
              {followers.map((p) => p.name).join(', ')}.
            </>,
            'Make home set',
            makeHome,
          )}
        {asking === 'delete' &&
          confirm(
            `“${set.name}”, its buttons and the folders in it will be removed.`,
            'Delete',
            () => {
              setAsking(null)
              onCommit(deleteSet(screen, set.id))
              setSelected(deck.home)
            },
            true,
          )}
      </section>
    </div>
  )
}
