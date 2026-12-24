import NotificationSettings from '../NotificationSettings'
import PlacePicker from '../PlacePicker'
import TodoEditor from '../TodoEditor'
import Card from '../ui/Card'

export default function PlannerSection() {
  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_26rem]">
      <TodoEditor />
      <div className="space-y-4">
        <Card title="Weather city">
          <PlacePicker />
        </Card>
        <NotificationSettings />
      </div>
    </div>
  )
}
