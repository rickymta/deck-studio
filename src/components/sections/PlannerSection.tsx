import type { OffPlugins } from '../../lib/plugins'
import NotificationSettings from '../NotificationSettings'
import PlacePicker from '../PlacePicker'
import TodoEditor from '../TodoEditor'
import Card from '../ui/Card'

/** To-dos and the weather city; the page is there as long as one of the two plugins is on. */
export default function PlannerSection({ off }: { off: OffPlugins }) {
  const city = (
    <Card title="Weather city">
      <PlacePicker />
    </Card>
  )
  if (off.has('planner')) return <div className="max-w-md">{city}</div>
  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_26rem]">
      <TodoEditor />
      <div className="space-y-4">
        {!off.has('weather') && city}
        <NotificationSettings about="todos" />
      </div>
    </div>
  )
}
