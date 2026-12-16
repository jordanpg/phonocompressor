// ESLint flat config: JavaScript's and typescript-eslint's recommended rules, the type-aware ones
// included (they catch unhandled promises across the Worker boundary). Formatting is Prettier's.
import js from "@eslint/js";
import { defineConfig, globalIgnores } from "eslint/config";
import globals from "globals";
import ts from "typescript-eslint";

export default defineConfig(
  globalIgnores(["dist/", "gen/"]),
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
    // This config and the build scripts run in Node and aren't part of the package (tsconfig.json
    // compiles src/ only), so they get the untyped rules.
    files: ["*.js", "scripts/**/*.mjs"],
    extends: [ts.configs.disableTypeChecked],
    languageOptions: { globals: globals.node },
  },
);
