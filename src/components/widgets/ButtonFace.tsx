import type { ButtonDef } from '../../lib/deck'
import FaceThumb from '../buttons/FaceThumb'

const SHAPE = 'h-full w-full rounded-[min(22cqmin,20px)]'

/** What a slot shows on the phone. Its parent must be a size container. */
export default function ButtonFace({
  button,
  back = false,
  dimmed = false,
}: {
  button: ButtonDef | undefined
  back?: boolean
  dimmed?: boolean
}) {
  if (back) {
    return (
      <span
        className={`${SHAPE} grid place-items-center border border-line bg-card text-[clamp(5px,16cqmin,18px)] text-muted`}
      >
        ← Back
      </span>
    )
  }
  if (!button) return <span className={`${SHAPE} block border border-line/70`} />
  return (
    <span
      className={`${SHAPE} flex flex-col items-center justify-center gap-[6cqh] overflow-hidden px-[5cqw] ${dimmed ? 'opacity-25' : ''}`}
      style={{ backgroundColor: button.bg, color: button.fg }}
    >
      {/* FaceThumb has a pixel size; here the picture follows the button instead. */}
      {button.face.kind !== 'none' && (
        <span className="grid size-[40cqmin] place-items-center *:size-full! *:text-center *:text-[34cqmin]!">
          <FaceThumb face={button.face} />
        </span>
      )}
      {button.label && (
        <span className="max-w-full truncate text-[clamp(5px,13cqmin,16px)] leading-tight">
          {button.label}
        </span>
      )}
    </span>
  )
}
