import js from "@eslint/js";
import globals from "globals";

export default [
  {
    ignores: ["node_modules/**", "styles.css"],
  },
  js.configs.recommended,
  {
    files: ["src/**/*.mjs", "tests/**/*.mjs"],
    languageOptions: {
      ecmaVersion: "latest",
      sourceType: "module",
      globals: {
        ...globals.browser,
        ...globals.node,
      },
    },
    rules: {
      "no-unused-vars": [
        "error",
        { argsIgnorePattern: "^_", caughtErrors: "none" },
      ],
      "no-empty": "off",
    },
  },
];
