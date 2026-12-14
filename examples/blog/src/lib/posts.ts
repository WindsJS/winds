export type Post = { slug: string; title: string; date: string; tags: string[]; body: string }

export const posts: Post[] = [
  {
    slug: 'hello-winds',
    title: 'Hello, Winds',
    date: '2026-01-05',
    tags: ['news'],
    body: 'Winds compiles each .winds file to a few lines of DOM code and a small runtime.',
  },
  {
    slug: 'pages-are-files',
    title: 'Pages are files',
    date: '2026-02-10',
    tags: ['guide'],
    body: 'A file in src/pages is a page, and its path is its URL. A layout wraps the pages of its folder.',
  },
  {
    slug: 'stores',
    title: 'Stores keep state between pages',
    date: '2026-03-15',
    tags: ['guide', 'news'],
    body: 'A file in src/stores is one object that every page and component can read and change.',
  },
]
