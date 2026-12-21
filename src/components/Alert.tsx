export default function Alert({ message }: { message: string | null }) {
  if (!message) return null
  return (
    <div role="alert" className="mt-2 rounded-lg border border-red-500 bg-red-950 p-3 text-red-200">
      {message}
    </div>
  )
}
