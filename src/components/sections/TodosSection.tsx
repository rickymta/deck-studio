import NotificationSettings from '../NotificationSettings'
import TodoEditor from '../TodoEditor'

export default function TodosSection() {
  return (
    <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_26rem]">
      <TodoEditor />
      <NotificationSettings about="todos" />
    </div>
  )
}
