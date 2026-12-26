import { useRef, useState } from 'react'
import Field, { inputClass } from '../ui/Field'

interface Props {
  label: string
  name: string
  onRename: (name: string) => void
}

/** The name of a button set. It cannot be blank: a cleared field gets the old name back. */
export default function SetName({ label, name, onRename }: Props) {
  const [blank, setBlank] = useState<string | null>(null)
  const before = useRef(name)
  return (
    <Field label={label}>
      <input
        value={blank ?? name}
        onFocus={() => {
          before.current = name
        }}
        onChange={(e) => {
          const next = e.target.value
          setBlank(next.trim() ? null : next)
          if (next.trim()) onRename(next)
        }}
        onBlur={() => {
          if (blank === null) return
          setBlank(null)
          if (name !== before.current) onRename(before.current)
        }}
        className={`${inputClass} w-full`}
      />
    </Field>
  )
}
