// ESLint flat config: JavaScript's and typescript-eslint's recommended rules, the type-aware ones
// included (they catch unhandled promises across the Worker boundary), and eslint-plugin-svelte's.
// Formatting is Prettier's, so the plugin's formatting rules are off.
import js from "@eslint/js";
import svelte from "eslint-plugin-svelte";
import { defineConfig, globalIgnores } from "eslint/config";
import globals from "globals";
import ts from "typescript-eslint";

import svelteConfig from "./svelte.config.js";

export default defineConfig(
  globalIgnores(["dist/"]),
  js.configs.recommended,
  ts.configs.recommendedTypeChecked,
  svelte.configs.recommended,
  svelte.configs.prettier,
  {
    languageOptions: {
      globals: globals.browser,
      parserOptions: {
        // The same for TypeScript and Svelte files, so the project service loads once.
        projectService: true,
        extraFileExtensions: [".svelte"],
        tsconfigRootDir: import.meta.dirname,
      },
    },
  },
  {
    files: ["**/*.svelte", "**/*.svelte.ts"],
    languageOptions: { parserOptions: { parser: ts.parser, svelteConfig } },
  },
  {
    // Build-time code runs in Node.
    files: ["vite.config.ts", "vite/**/*.ts", "*.js"],
    languageOptions: { globals: globals.node },
  },
);
