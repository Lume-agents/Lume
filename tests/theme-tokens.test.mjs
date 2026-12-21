import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const themeCss = readFileSync(new URL("../src/lib/themeTokens.css", import.meta.url), "utf8");
const appCss = readFileSync(new URL("../src/app.css", import.meta.url), "utf8");

assert.match(appCss, /@import "\.\/lib\/themeTokens\.css"/);
const semanticScope = themeCss.match(/:root, \[data-appearance\] \{([^}]+)\}/)?.[1];
assert.ok(semanticScope, "semantic tokens must resolve inside each theme scope");
for (const token of ["user-light", "user-dark", "user-line-light", "user-line-dark", "ink-light", "ink-dark", "code-light", "code-dark", "accent-soft-light", "accent-soft-dark", "subtle-light", "subtle-dark"]) {
  assert.ok(semanticScope.includes(`--lume-${token}:`), `missing semantic token ${token}`);
}
for (const name of ["forest", "ocean", "violet", "ember"]) {
  const palette = themeCss.match(new RegExp(`\\[data-appearance="${name}"\\] \\{([^}]+)\\}`))?.[1];
  assert.ok(palette, `missing palette ${name}`);
  for (const token of ["accent", "surface-light", "surface-dark", "canvas-light", "canvas-dark"]) {
    assert.ok(palette.includes(`--lume-${token}:`), `missing ${token} in ${name}`);
  }
}

console.log("theme token test suite passed");
