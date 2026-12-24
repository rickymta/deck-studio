export default function Alert({ message }: { message: string | null }) {
  if (!message) return null
  return (
    <div
      role="alert"
      className="mt-2 rounded-lg border border-danger/50 bg-danger/10 p-3 text-danger"
    >
      {message}
    </div>
  )
}
