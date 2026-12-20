import js from '@eslint/js'
import globals from 'globals'
import ts from '@typescript-eslint/parser'

export default [
  { ignores: ['ui/dist/**', 'target/**', 'src-tauri/runtime/**', 'dist/**'] },
  js.configs.recommended,
  { files: ['public/**/*.js', 'tools/visual-oracle/*.js'], languageOptions: {globals:{...globals.browser, mermaid:'readonly'}} },
  { files: ['**/*.mjs', 'tools/*.cjs'], languageOptions: {globals:globals.node} },
  { files: ['ui/shared/**/*.ts'], languageOptions: {parser:ts, globals:globals.browser},
    // The strict TypeScript compiler checks declarations and type-only parameters.
    rules: {'no-undef':'off','no-unused-vars':'off'} },
]
