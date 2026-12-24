import type { ComponentProps } from 'react'

const VARIANTS = {
  primary: 'border-transparent bg-accent font-semibold text-bg enabled:hover:brightness-110',
  outline: 'border-line text-text enabled:hover:bg-white/5',
  danger: 'border-line text-danger enabled:hover:border-danger/50 enabled:hover:bg-danger/10',
}
const SIZES = {
  sm: 'px-3 py-1.5 text-sm',
  xs: 'px-2 py-0.5 text-xs',
}

interface Props extends ComponentProps<'button'> {
  variant?: keyof typeof VARIANTS
  size?: keyof typeof SIZES
}

export default function Button({
  variant = 'outline',
  size = 'sm',
  className = '',
  type = 'button',
  ...rest
}: Props) {
  return (
    <button
      type={type}
      className={`rounded-lg border disabled:opacity-40 ${VARIANTS[variant]} ${SIZES[size]} ${className}`}
      {...rest}
    />
  )
}
