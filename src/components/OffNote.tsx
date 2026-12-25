/** Says that phones do not get this, because its plugin is off. */
export default function OffNote({ what, plugin }: { what: 'widget' | 'button'; plugin: string }) {
  return (
    <p className="rounded-lg border border-warn/40 bg-warn/10 p-2 text-xs text-warn">
      Phones do not get this {what} while “{plugin}” is off. Turn it on under Plugins.
    </p>
  )
}
