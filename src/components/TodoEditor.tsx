import { invoke } from '@tauri-apps/api/core'
import { useCallback, useState } from 'react'
import { canMove, formatDue, sortTodos, validateTodo, type Todo } from '../lib/dashboard'
import { useDashboardChanged } from '../lib/useDashboardChanged'
import Alert from './Alert'

const KINDS: ['agenda'] = ['agenda']
const input =
  'w-full rounded border border-zinc-700 bg-zinc-800 px-3 py-2 text-zinc-100 placeholder:text-zinc-500'
const btn = 'rounded border border-zinc-600 px-3 py-1 text-sm hover:bg-zinc-800 disabled:opacity-40'

interface Draft {
  title: string
  note: string
  due: string
  dueTime: string
}

export default function TodoEditor() {
  const [todos, setTodos] = useState<Todo[]>([])
  const [failure, setFailure] = useState<string | null>(null)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [liveError, setLiveError] = useState<string | null>(null)
  const [draft, setDraft] = useState<Draft>({ title: '', note: '', due: '', dueTime: '' })
  const [editing, setEditing] = useState<{ id: string; draft: Draft } | null>(null)
  const [busy, setBusy] = useState(false)
  const [pendingDelete, setPendingDelete] = useState<string | null>(null)

  const load = useCallback(() => {
    invoke<Todo[]>('list_todos')
      .then((next) => {
        setTodos(next)
        setLoadError(null)
      })
      .catch((e: unknown) => setLoadError(String(e)))
  }, [])
  useDashboardChanged(KINDS, load, setLiveError)

  const run = (p: Promise<unknown>, after?: () => void) =>
    p
      .then(() => {
        setFailure(null)
        after?.()
        load()
      })
      .catch((e: unknown) => {
        setFailure(String(e))
        load()
      })

  const guarded = (p: Promise<unknown>, after?: () => void) => {
    setBusy(true)
    return run(p, after).finally(() => setBusy(false))
  }

  const add = () => {
    const problem = validateTodo(draft.title, draft.note, draft.due, draft.dueTime)
    if (busy) return
    if (problem) return setFailure(problem)
    void guarded(
      invoke('add_todo', {
        title: draft.title.trim(),
        note: draft.note,
        due: draft.due || null,
        dueTime: draft.due && draft.dueTime ? draft.dueTime : null,
      }),
      () => setDraft({ title: '', note: '', due: '', dueTime: '' }),
    )
  }

  const saveEdit = () => {
    if (!editing) return
    const d = editing.draft
    const problem = validateTodo(d.title, d.note, d.due, d.dueTime)
    if (busy) return
    if (problem) return setFailure(problem)
    void guarded(
      invoke('update_todo', {
        id: editing.id,
        title: d.title.trim(),
        note: d.note,
        due: d.due || null,
        dueTime: d.due && d.dueTime ? d.dueTime : null,
      }),
      () => setEditing(null),
    )
  }

  const sorted = sortTodos(todos)

  const move = (index: number, dir: -1 | 1) => {
    const target = index + dir
    if (!canMove(sorted, index, dir)) return
    const ids = sorted.map((t) => t.id)
    ;[ids[index], ids[target]] = [ids[target], ids[index]]
    void run(invoke('reorder_todos', { ids }))
  }

  const remove = (id: string) => {
    if (pendingDelete !== id) {
      setPendingDelete(id)
      return
    }
    setPendingDelete(null)
    void run(invoke('remove_todo', { id }))
  }

  return (
    <section className="mt-8">
      <h2 className="text-sm uppercase tracking-wide text-zinc-400">To-dos</h2>
      <Alert message={failure} />
      <Alert message={loadError} />
      <Alert message={liveError} />
      <form
        className="mt-2 space-y-2"
        onSubmit={(e) => {
          e.preventDefault()
          add()
        }}
      >
        <input
          aria-label="Title"
          placeholder="Title"
          value={draft.title}
          onChange={(e) => setDraft({ ...draft, title: e.target.value })}
          className={input}
        />
        <textarea
          aria-label="Note"
          placeholder="Note (optional)"
          rows={2}
          value={draft.note}
          onChange={(e) => setDraft({ ...draft, note: e.target.value })}
          className={input}
        />
        <div className="flex items-center gap-3">
          <input
            type="date"
            aria-label="Due date"
            value={draft.due}
            onChange={(e) =>
              setDraft({
                ...draft,
                due: e.target.value,
                dueTime: e.target.value ? draft.dueTime : '',
              })
            }
            className="rounded border border-zinc-700 bg-zinc-800 px-3 py-2 text-zinc-100 [color-scheme:dark]"
          />
          <input
            type="time"
            aria-label="Due time"
            value={draft.dueTime}
            disabled={draft.due === ''}
            onChange={(e) => setDraft({ ...draft, dueTime: e.target.value })}
            className="rounded border border-zinc-700 bg-zinc-800 px-3 py-2 text-zinc-100 [color-scheme:dark] disabled:opacity-40"
          />
          <button type="submit" disabled={busy} className={btn}>
            Add
          </button>
        </div>
      </form>
      {sorted.length === 0 ? (
        <p className="mt-4 text-zinc-400">No to-dos yet.</p>
      ) : (
        <ul className="mt-4 divide-y divide-zinc-800">
          {sorted.map((todo, i) => (
            <li key={todo.id} className="py-2">
              {editing?.id === todo.id ? (
                <div className="space-y-2">
                  <input
                    aria-label="Edit title"
                    value={editing.draft.title}
                    onChange={(e) =>
                      setEditing({
                        id: todo.id,
                        draft: { ...editing.draft, title: e.target.value },
                      })
                    }
                    className={input}
                  />
                  <textarea
                    aria-label="Edit note"
                    rows={2}
                    value={editing.draft.note}
                    onChange={(e) =>
                      setEditing({ id: todo.id, draft: { ...editing.draft, note: e.target.value } })
                    }
                    className={input}
                  />
                  <div className="flex items-center gap-3">
                    <input
                      type="date"
                      aria-label="Edit due date"
                      value={editing.draft.due}
                      onChange={(e) =>
                        setEditing({
                          id: todo.id,
                          draft: {
                            ...editing.draft,
                            due: e.target.value,
                            dueTime: e.target.value ? editing.draft.dueTime : '',
                          },
                        })
                      }
                      className="rounded border border-zinc-700 bg-zinc-800 px-3 py-2 text-zinc-100 [color-scheme:dark]"
                    />
                    <input
                      type="time"
                      aria-label="Edit due time"
                      value={editing.draft.dueTime}
                      disabled={editing.draft.due === ''}
                      onChange={(e) =>
                        setEditing({
                          id: todo.id,
                          draft: { ...editing.draft, dueTime: e.target.value },
                        })
                      }
                      className="rounded border border-zinc-700 bg-zinc-800 px-3 py-2 text-zinc-100 [color-scheme:dark] disabled:opacity-40"
                    />
                    <button type="button" disabled={busy} onClick={saveEdit} className={btn}>
                      Save
                    </button>
                    <button type="button" onClick={() => setEditing(null)} className={btn}>
                      Cancel
                    </button>
                  </div>
                </div>
              ) : (
                <div className="flex items-center gap-3">
                  <input
                    type="checkbox"
                    aria-label={`Done: ${todo.title}`}
                    checked={todo.done}
                    onChange={(e) =>
                      void run(invoke('set_todo_done', { id: todo.id, done: e.target.checked }))
                    }
                  />
                  <div className="flex-1">
                    <p className={todo.done ? 'text-zinc-500 line-through' : ''}>{todo.title}</p>
                    {(todo.note || todo.due) && (
                      <p className="text-sm text-zinc-400">
                        {formatDue(todo.due, todo.dueTime)}
                        {todo.due && todo.note ? ' · ' : ''}
                        {todo.note}
                      </p>
                    )}
                  </div>
                  <button
                    type="button"
                    aria-label={`Move ${todo.title} up`}
                    disabled={!canMove(sorted, i, -1)}
                    onClick={() => move(i, -1)}
                    className={btn}
                  >
                    ↑
                  </button>
                  <button
                    type="button"
                    aria-label={`Move ${todo.title} down`}
                    disabled={!canMove(sorted, i, 1)}
                    onClick={() => move(i, 1)}
                    className={btn}
                  >
                    ↓
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setPendingDelete(null)
                      setEditing({
                        id: todo.id,
                        draft: {
                          title: todo.title,
                          note: todo.note,
                          due: todo.due ?? '',
                          dueTime: todo.dueTime ?? '',
                        },
                      })
                    }}
                    className={btn}
                  >
                    Edit
                  </button>
                  {pendingDelete === todo.id ? (
                    <span
                      role="group"
                      aria-label={`Confirm delete ${todo.title}`}
                      className="flex gap-2"
                    >
                      <button
                        type="button"
                        onClick={() => remove(todo.id)}
                        className="rounded border border-red-500 px-3 py-1 text-sm text-red-200 hover:bg-red-950"
                      >
                        Confirm
                      </button>
                      <button type="button" onClick={() => setPendingDelete(null)} className={btn}>
                        Cancel
                      </button>
                    </span>
                  ) : (
                    <button type="button" onClick={() => remove(todo.id)} className={btn}>
                      Delete
                    </button>
                  )}
                </div>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
