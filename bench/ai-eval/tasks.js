// The eval's tasks: what a developer asks an agent for, the files the answer must contain, and the
// files the project already has. Each task needs only the forms that spec/llms.txt teaches.

const products = `export type Product = { id: number; name: string; price: number }

export const products: Product[] = [
  { id: 1, name: 'Keyboard', price: 49 },
  { id: 2, name: 'Mouse', price: 19 },
  { id: 3, name: 'Monitor', price: 189 },
]
`

const posts = `export type Post = { slug: string; title: string; date: string; html: string }

export const posts: Post[] = [
  { slug: 'hello', title: 'Hello, Winds', date: '2026-01-10', html: '<p>The first post.</p>' },
  { slug: 'signals', title: 'How signals work', date: '2026-02-03', html: '<p>State, derived values and effects.</p>' },
]
`

/** @type {Array<{ id: string, ask: string, files: string[], given?: Record<string, string> }>} */
export const tasks = [
  {
    id: 'counter',
    ask: 'A counter with − and + buttons and a Reset button. It takes a `start` prop (default 0) and a `step` prop (default 1). Reset goes back to `start`. − is disabled at 0.',
    files: ['src/components/Counter.winds'],
  },
  {
    id: 'todo-list',
    ask: 'A todo list: a form with a text input and an Add button (Enter adds too, blank text is ignored), then the todos, each with a checkbox and a Delete button, then how many are left. Show "Nothing to do" when the list is empty.',
    files: ['src/components/TodoList.winds'],
  },
  {
    id: 'login-form',
    ask: 'A login form with email and password fields and a "Show password" checkbox. The email field has focus when the form appears. The submit button stays disabled until the email contains @ and the password has at least 8 characters. Submitting calls the `onlogin` prop with `{ email, password }` without reloading the page.',
    files: ['src/components/LoginForm.winds'],
  },
  {
    id: 'tabs',
    ask: 'A Tabs component: a `tabs` prop with the labels, a row of buttons where the active one has the class `active`, and below them a panel that the parent renders through a `panel` snippet prop, which receives the active label. Use it on the home page with the tabs Profile, Billing and Security.',
    files: ['src/components/Tabs.winds', 'src/pages/index.winds'],
  },
  {
    id: 'modal',
    ask: 'A Modal component with a `title` prop, an `open` prop the parent binds two-way, and its children as the body. It closes from its × button, from a click on the backdrop outside the box, and from the Escape key. The home page has a button that opens it.',
    files: ['src/components/Modal.winds', 'src/pages/index.winds'],
  },
  {
    id: 'cart',
    ask: 'A cart store with its lines (a product and a quantity), `add(product)` that raises the quantity when the product is already there, `remove(id)`, `clear()`, the number of units and the total price. A ProductCard component shows a product with an "Add to cart" button. A CartSummary component lists the lines with a remove button each, the total and a Clear button, or "Your cart is empty".',
    files: ['src/stores/cart.winds', 'src/components/ProductCard.winds', 'src/components/CartSummary.winds'],
    given: { 'src/lib/products.ts': products },
  },
  {
    id: 'blog',
    ask: 'A blog. The home page lists the posts newest first, each with its date and a link to its page. A post page at /posts/<slug> shows the title as the document title and as a heading, the date and the post, whose `html` is trusted HTML. An unknown slug answers 404 with "No such post".',
    files: ['src/pages/index.winds', 'src/pages/posts/[slug].winds'],
    given: { 'src/lib/posts.ts': posts },
  },
  {
    id: 'latest-posts',
    ask: 'A component that fetches https://jsonplaceholder.typicode.com/posts?_limit=5 and lists the post titles. It shows "Loading…" while it waits, and the error message with a Retry button, which fetches again, when the request fails.',
    files: ['src/components/LatestPosts.winds'],
  },
  {
    id: 'country-search',
    ask: 'A `countries` prop (an array of names) and a search box that filters them as you type, ignoring case. Show how many match, and `No match for "<text>"` when none does.',
    files: ['src/components/CountrySearch.winds'],
  },
  {
    id: 'url-search',
    ask: 'A /search page that searches the products by name. The text lives in the URL as ?q=…: opening /search?q=key shows the matches for "key", and typing in the search box updates the URL without a reload.',
    files: ['src/pages/search.winds'],
    given: { 'src/lib/products.ts': products },
  },
  {
    id: 'stopwatch',
    ask: 'A stopwatch that shows the elapsed seconds with one decimal, with a Start/Stop button and a Reset button. It pauses by itself when the browser tab is hidden. Stop its timer when it stops and when the component goes away.',
    files: ['src/components/Stopwatch.winds'],
  },
  {
    id: 'theme-toggle',
    ask: 'A button that switches the site between a light and a dark theme by setting `data-theme` on the <html> element. It remembers the choice in localStorage and starts from the saved choice, or else from the system preference. Pages also render on the server.',
    files: ['src/components/ThemeToggle.winds'],
  },
  {
    id: 'button',
    ask: 'A reusable Button: a `variant` prop (primary, secondary or danger; primary by default), a `size` prop (sm, md or lg; md by default), and a `loading` prop that disables it and shows "Loading…" in place of its children. Every other attribute, such as type, onclick or aria-label, goes to the <button>.',
    files: ['src/components/Button.winds'],
  },
  {
    id: 'faq',
    ask: 'An FAQ accordion: an `items` prop of `{ question, answer }`. Clicking a question opens its answer and closes the open one; clicking the open one closes it. The questions are numbered 1, 2, 3…',
    files: ['src/components/Faq.winds'],
  },
  {
    id: 'sortable-table',
    ask: 'A table of users from a `users` prop of `{ id, name, email, age }`. Clicking a column header sorts by that column, clicking it again reverses the order, and the sorted header shows ▲ or ▼. Do not reorder the array the parent passed.',
    files: ['src/components/UserTable.winds'],
  },
  {
    id: 'pagination',
    ask: 'A list that shows an `items` prop (strings) 10 per page, with Previous and Next buttons that are disabled at the ends and a "Page 2 of 5" label. It goes back to the first page when the items change.',
    files: ['src/components/Paginated.winds'],
  },
  {
    id: 'star-rating',
    ask: 'A five-star rating input whose `value` prop the parent binds two-way. Hovering a star previews that rating, clicking sets it, and the left and right arrow keys change it when the stars have focus. The home page shows one and the chosen value as text.',
    files: ['src/components/StarRating.winds', 'src/pages/index.winds'],
  },
  {
    id: 'site-layout',
    ask: 'A site with a header nav (Home and About) that marks the link of the page on screen, a footer with the current year, a home page, an About page with its own document title, and an error page that shows the status and the message with a link home.',
    files: ['src/pages/_layout.winds', 'src/pages/_error.winds', 'src/pages/index.winds', 'src/pages/about.winds'],
  },
  {
    id: 'order-status',
    ask: "An order's `status` prop (pending, paid, shipped, delivered or cancelled) shown as a colored badge with a label, and a progress bar for the first four steps that is hidden when the order is cancelled.",
    files: ['src/components/OrderStatus.winds'],
  },
  {
    id: 'settings-form',
    ask: 'A settings form: a display name, a language select (English, Thai, Japanese), checkboxes for the notification channels email, sms and push kept in one array, a light/dark/system theme as radio buttons, and a font size slider from 12 to 24 that shows its value. Save calls the `onsave` prop with all the values.',
    files: ['src/components/Settings.winds'],
  },
]
