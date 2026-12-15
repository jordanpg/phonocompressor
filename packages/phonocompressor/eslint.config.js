// ESLint flat config: JavaScript's and typescript-eslint's recommended rules, the type-aware ones
// included (they catch unhandled promises across the Worker boundary). Formatting is Prettier's.
import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import globals from "globals";
import ts from "typescript-eslint";

export default defineConfig(
  globalIgnores(["dist/"]),
  js.configs.recommended,
  ts.configs.recommendedTypeChecked,
  {
    languageOptions: {
      // The engine runs on a page and in its Worker.
      globals: { ...globals.browser, ...globals.worker },
      parserOptions: {
        projectService: true,
        tsconfigRootDir: import.meta.dirname,
      },
    },
  },
  {
    // This config runs in Node and isn't part of the package (tsconfig.json compiles src/ only),
    // so it gets the untyped rules.
    files: ["*.js"],
    extends: [ts.configs.disableTypeChecked],
    languageOptions: { globals: globals.node },
  },
);
