import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'
import { loadWASM, OnigScanner, OnigString } from 'vscode-oniguruma'
import { INITIAL, parseRawGrammar, Registry } from 'vscode-textmate'

const file = fileURLToPath(new URL('../../../editors/vscode/syntaxes/winds.tmLanguage.json', import.meta.url))
const wasm = readFileSync(createRequire(import.meta.url).resolve('vscode-oniguruma/release/onig.wasm'))

// VS Code always has the TypeScript and CSS grammars; empty stand-ins keep the rules that embed them,
// which the engine drops when the grammar is missing.
const stand_ins: Record<string, object> = {
  'source.ts': { scopeName: 'source.ts', patterns: [], repository: { expression: { patterns: [] } } },
  'source.css': { scopeName: 'source.css', patterns: [] },
}

// The engine VS Code runs.
const grammar = loadWASM(wasm.buffer).then(() =>
  new Registry({
    onigLib: Promise.resolve({ createOnigScanner: (p) => new OnigScanner(p), createOnigString: (s) => new OnigString(s) }),
    loadGrammar: async (scope) =>
      scope === 'source.winds' ? parseRawGrammar(readFileSync(file, 'utf8'), file) : (stand_ins[scope] as any),
  }).loadGrammar('source.winds'),
)

/** Tokenizes `src`; the result gives the scopes of the first token whose text is `text`, on line `line` if given. */
async function scopes(src: string) {
  const g = (await grammar)!
  const tokens: [number, string, string][] = []
  let state = INITIAL
  for (const [n, line] of src.split('\n').entries()) {
    const r = g.tokenizeLine(line, state)
    for (const t of r.tokens) tokens.push([n + 1, line.slice(t.startIndex, t.endIndex), t.scopes.join(' ')])
    state = r.ruleStack
  }
  return (text: string, line?: number) => tokens.find(([n, t]) => t === text && (!line || n === line))?.[2] ?? `no ${text}`
}

test('the editor grammar splits logic, markup and style where the compiler does', async () => {
  const at = await scopes(
    [
      "prop title = 'Todos'",
      'state todos: Todo[] = []',
      'effect {',
      '  document.title = title',
      '}',
      '',
      '<h1>{title}</h1>',
      '@for (todo of todos; key todo.id) {',
      '  <TodoItem {todo} href="/todos/{todo.id}" />',
      '} @empty {',
      '  <p>None &amp; more</p>',
      '}',
      '@snippet row(item) {',
      '  <li>{item}</li>',
      '}',
      '@render row(todos[0])',
      '',
      '<style>',
      '  p { color: red }',
      '</style>',
    ].join('\n'),
  )
  expect(at('prop')).toBe('source.winds meta.embedded.block.logic.winds meta.var.expr.winds storage.type.winds')
  expect(at('state')).toContain('storage.type.winds')
  expect(at('effect')).toContain('keyword.control.effect.winds')
  expect(at('h1')).toBe('source.winds meta.tag.winds entity.name.tag.winds')
  expect(at('title', 7)).toBe('source.winds meta.embedded.expression.winds')
  expect(at('@for')).toContain('keyword.control.flow.winds')
  expect(at('of')).toContain('keyword.operator.expression.of.ts')
  expect(at('key')).toContain('keyword.control.winds')
  expect(at('TodoItem')).toContain('support.class.component.winds')
  expect(at('/todos/')).toContain('string.quoted.double.winds')
  expect(at('todo.id', 9)).toContain('string.quoted.double.winds meta.embedded.expression.winds')
  expect(at('}', 10)).toContain('punctuation.definition.block.end.winds')
  expect(at('@empty')).toContain('keyword.control.flow.winds')
  expect(at('&amp;')).toContain('constant.character.entity.winds')
  expect(at('row')).toContain('entity.name.function.winds')
  expect(at('@render')).toContain('keyword.control.flow.winds')
  expect(at('  p { color: red }')).toContain('meta.embedded.block.css')

  // Markup from the first line leaves no logic, as in the compiler.
  for (const first of ['<p>hi</p>', '<!-- a -->', '@if (ok) {']) {
    const b = (await scopes(`${first}\n<b>x</b>`))('b')
    expect(b).toContain('entity.name.tag.winds')
    expect(b).not.toContain('logic')
  }
})
