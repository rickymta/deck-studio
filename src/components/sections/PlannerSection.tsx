import NotificationSettings from '../NotificationSettings'
import PlacePicker from '../PlacePicker'
import TodoEditor from '../TodoEditor'

export default function PlannerSection() {
  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_26rem]">
      <TodoEditor />
      <div className="space-y-4">
        <PlacePicker />
        <NotificationSettings />
      </div>
    </div>
  )
}
