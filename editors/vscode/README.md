# Winds for VS Code

Highlighting for `.winds` files, and the problems, formatting and fixes of `winds check` as you type.

- The logic is colored as TypeScript, the markup as HTML with `{expressions}` and `@` blocks, and `<style>` as CSS.
- Problems, formatting and fixes come from `winds lsp`, run from the `windsjs` installed in the project, so the editor and `winds check` always agree. Without `windsjs`, files are only highlighted.
- Type errors (`W0003`) are not shown as you type: run `winds check` for them.

## Use

Format Document formats the file. A problem with a fix offers it as a quick fix (Ctrl+.), and `source.fixAll.winds` applies every fix at once. To format and fix on save, add this to your settings:

```json
"[winds]": {
  "editor.defaultFormatter": "mysbryce.winds",
  "editor.formatOnSave": true,
  "editor.codeActionsOnSave": { "source.fixAll.winds": "explicit" }
}
```

## Build

```sh
cd editors/vscode
npm install
npx @vscode/vsce package
code --install-extension winds-0.1.0.vsix
```
