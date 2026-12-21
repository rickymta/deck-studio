import NotificationSettings from './NotificationSettings'
import PlacePicker from './PlacePicker'
import SlideOrder from './SlideOrder'
import TodoEditor from './TodoEditor'

export default function DashboardPanel() {
  return (
    <div>
      <PlacePicker />
      <SlideOrder />
      <TodoEditor />
      <NotificationSettings />
    </div>
  )
}
