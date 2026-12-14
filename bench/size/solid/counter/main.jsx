import { createMemo, createSignal } from 'solid-js'
import { render } from '@solidjs/web'

function App() {
  const [count, setCount] = createSignal(0)
  const double = createMemo(() => count() * 2)
  return (
    <>
      <button onClick={() => setCount((c) => c + 1)}>
        Clicked {count()} {count() === 1 ? 'time' : 'times'}
      </button>
      <p>Double: {double()}</p>
    </>
  )
}

render(() => <App />, document.getElementById('app'))
