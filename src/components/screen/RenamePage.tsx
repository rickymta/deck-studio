import { useState } from 'react'
import { MAX_NAME, PAGE_ICONS } from '../../lib/pagesEdit'
import type { PanelPage } from '../../lib/panel'
import PageIcon from '../pages/PageIcon'
import Button from '../ui/Button'
import Field, { inputClass } from '../ui/Field'

interface Props {
  page: PanelPage
  onDone: (patch: Pick<PanelPage, 'name' | 'icon'>) => void
  onCancel: () => void
}

/** The name and icon of a page, inside a dialog. */
export default function RenamePage({ page, onDone, onCancel }: Props) {
  const [name, setName] = useState(page.name)
  const [icon, setIcon] = useState(page.icon)
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        if (name.trim()) onDone({ name: name.trim(), icon })
      }}
    >
      <Field label="Name">
        <input
          autoFocus
          value={name}
          maxLength={MAX_NAME}
          onFocus={(e) => e.target.select()}
          onChange={(e) => setName(e.target.value)}
          className={`${inputClass} w-full`}
        />
      </Field>
      <div role="group" aria-label="Icon" className="mt-4 flex flex-wrap gap-1">
        {PAGE_ICONS.map((option) => (
          <button
            key={option}
            type="button"
            aria-label={option}
            title={option}
            aria-pressed={option === icon}
            onClick={() => setIcon(option)}
            className={`grid h-9 w-9 place-items-center rounded-lg hover:bg-white/5 ${option === icon ? 'bg-accent/10 text-accent' : 'text-muted'}`}
          >
            <PageIcon name={option} />
          </button>
        ))}
      </div>
      <div className="mt-5 flex justify-end gap-2">
        <Button onClick={onCancel}>Cancel</Button>
        <Button type="submit" variant="primary" disabled={!name.trim()}>
          Done
        </Button>
      </div>
    </form>
  )
}
