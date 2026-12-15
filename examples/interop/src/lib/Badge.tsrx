// A Ripple component: it reads its props as Winds updates them.
export default function Badge(props: { label: string; count: number; children?: any }) @{
  <p class="ripple">
    {props.label}
    {': '}
    {props.count}
    {props.children}
  </p>
}
