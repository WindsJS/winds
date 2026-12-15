// A React component: Winds passes its state as props and its markup as children.
import type { ReactNode } from 'react'

export default function Likes({ count, onLike, children }: { count: number; onLike: () => void; children?: ReactNode }) {
  return (
    <div className="react">
      <button onClick={onLike}>React likes: {count}</button>
      {children}
    </div>
  )
}
