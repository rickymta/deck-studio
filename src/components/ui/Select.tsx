import type { ComponentProps } from 'react'
import { inputClass } from './Field'

export interface SelectOption {
  value: string
  label: string
}

interface Props extends Omit<ComponentProps<'select'>, 'onChange' | 'children'> {
  options: SelectOption[]
  onChange: (value: string) => void
}

export default function Select({ options, onChange, className = '', ...rest }: Props) {
  return (
    <select
      onChange={(e) => onChange(e.target.value)}
      className={`${inputClass} ${className}`}
      {...rest}
    >
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  )
}
