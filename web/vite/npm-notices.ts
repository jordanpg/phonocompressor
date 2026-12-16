// Third-party notices for the npm packages bundled into web/dist. The engine package's
// third-party-notices.html (written by crates/wasm/notices.mjs) covers the .wasm's crates and
// phono.bin's data; this adds every npm package with code in the app's JavaScript, the main
// bundle and the Worker's. The list comes from the modules Rolldown rendered into the output (a
// module tree-shaken to nothing doesn't count), and each package's text from its own license
// files.
//
// The build fails on a package whose license isn't in ACCEPTED, on a package with no license file,
// and on a bundled module it can't attribute (an unknown virtual module, or a file outside the
// repo and node_modules). Dev tools (Vite's own dependencies, TypeScript, ESLint, Prettier) never
// reach the output, so they aren't listed.

import { readdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, isAbsolute, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import type { Plugin, Rolldown } from "vite";

/**
 * Licenses accepted for bundled packages. Tried in order: a package offering a choice
 * (`MIT OR Apache-2.0`) is listed under the first one here. The crates' list
 * (crates/wasm/about.toml) less Unicode-3.0, which no package needs. Check a new license against
 * conductor/product-guidelines.md ("License-clean distribution") before adding it.
 */
export const ACCEPTED = ["MIT", "Apache-2.0"] as const;

const WEB = fileURLToPath(new URL("../", import.meta.url));
const REPO = fileURLToPath(new URL("../../", import.meta.url));
const NODE_MODULES = "/node_modules/";

/**
 * Virtual modules that the build adds, by id prefix, and the package whose code they are. `from`
 * names the package to resolve it from, when web/ doesn't depend on it directly.
 */
const VIRTUAL: readonly { prefix: string; pkg: string; from?: string }[] = [
  // The module-preload polyfill and the dynamic-import preload helper.
  { prefix: "\0vite/", pkg: "vite" },
  // Rolldown's runtime helpers (CommonJS interop, lazy init); Vite bundles with Rolldown.
  { prefix: "\0rolldown/runtime", pkg: "rolldown", from: "vite" },
];

/** A license file whose text is kept: LICENSE*, LICENCE*, COPYING* and Apache's NOTICE*. */
const LICENSE_FILE = /^(licen[cs]e|copying|notice)/i;

/**
 * Where a license file starts listing the package's own bundled dependencies (Vite's and
 * Rolldown's LICENSE.md do). That code is in the package's tools, not in our output, so the text
 * stops there.
 */
const BUNDLED_DEPS = /^# Licenses of bundled dependencies\b/m;

/** A bundled package: its license and texts, read from its directory. */
export interface BundledPackage {
  name: string;
  version: string;
  /** The `license` field of its package.json. */
  declared: string;
  /** The accepted license we use it under. */
  license: string;
  texts: { file: string; text: string; trimmed: boolean }[];
}

const isCss = (id: string): boolean => /\.css$|[?&]lang\.css$/.test(id);

/**
 * The modules rendered into the main and Worker bundles. Add `workerPlugin()` to
 * `worker.plugins`, since the main build's plugins don't run on Worker bundles, and call `reset()`
 * at the start of the main build. Vite bundles each Worker while transforming the main build, so
 * the Workers' modules are in by the main build's `generateBundle`.
 */
export class BundledModules {
  #ids = new Set<string>();
  #workerBuilds = 0;

  reset(): void {
    this.#ids.clear();
    this.#workerBuilds = 0;
  }

  /** Records a bundle's modules that have code in it. CSS counts, though it's rendered apart. */
  add(bundle: Rolldown.OutputBundle): void {
    for (const out of Object.values(bundle)) {
      if (out.type !== "chunk") continue;
      for (const [id, mod] of Object.entries(out.modules)) {
        if (mod.renderedLength > 0 || isCss(id)) this.#ids.add(id);
      }
    }
  }

  /** For `worker.plugins`: records each Worker bundle's modules. */
  workerPlugin(): Plugin {
    return {
      name: "phono-npm-notices:worker",
      generateBundle: (_options, bundle) => {
        this.#workerBuilds++;
        this.add(bundle);
      },
    };
  }

  /**
   * Fails if the main bundle holds a Worker (a .js asset: Vite emits Worker bundles as assets of
   * the main build) but no Worker build was recorded, as when `workerPlugin()` isn't in
   * `worker.plugins`.
   */
  checkWorkers(bundle: Rolldown.OutputBundle): void {
    const workers = Object.values(bundle).filter(
      (out) => out.type === "asset" && /\.m?js$/.test(out.fileName),
    );
    if (workers.length > 0 && this.#workerBuilds === 0) {
      throw new Error(
        `the bundle has Workers (${workers.map((w) => w.fileName).join(", ")}) but their ` +
          "modules weren't recorded; add BundledModules.workerPlugin() to worker.plugins",
      );
    }
  }

  /** The bundled packages, sorted by name. Throws, listing every problem, if any isn't clean. */
  packages(): BundledPackage[] {
    const problems: string[] = [];
    const dirs = new Set<string>();
    for (const id of this.#ids) {
      try {
        const dir = packageDir(id);
        if (dir) dirs.add(dir);
      } catch (e) {
        problems.push(e instanceof Error ? e.message : String(e));
      }
    }
    const packages: BundledPackage[] = [];
    for (const dir of dirs) {
      try {
        packages.push(readPackage(dir));
      } catch (e) {
        problems.push(e instanceof Error ? e.message : String(e));
      }
    }
    if (problems.length > 0) throw new Error(problems.join("\n"));
    return packages.sort(
      (a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version),
    );
  }
}

/** The directory of the package a module belongs to, or undefined if the module is ours. */
function packageDir(id: string): string | undefined {
  const virtual = VIRTUAL.find((v) => id.startsWith(v.prefix));
  if (virtual) return resolvePackage(virtual.pkg, virtual.from);
  if (id.startsWith("\0")) {
    throw new Error(`bundled virtual module ${JSON.stringify(id)} has no known package`);
  }
  const path = id.split("?")[0] ?? id;
  const at = path.lastIndexOf(NODE_MODULES);
  if (at >= 0) {
    const parts = path.slice(at + NODE_MODULES.length).split("/");
    const nameParts = parts[0]?.startsWith("@") ? 2 : 1;
    return path.slice(0, at + NODE_MODULES.length) + parts.slice(0, nameParts).join("/");
  }
  // Ours: web/'s sources, or the engine package (packages/phonocompressor, a workspace link, so
  // its modules resolve here and not under node_modules). It is Apache-2.0 like the rest of the
  // repo, and the .wasm's crates are in its own notices.
  if (isAbsolute(path) && !relative(REPO, path).startsWith("..")) return undefined;
  throw new Error(`bundled module ${path} is in neither the repo nor node_modules`);
}

/** A package's directory, resolved from web/ or from the package `from`. */
function resolvePackage(pkg: string, from?: string): string {
  const base = from ? join(resolvePackage(from), "package.json") : join(WEB, "package.json");
  try {
    return dirname(createRequire(base).resolve(`${pkg}/package.json`));
  } catch {
    throw new Error(`can't find package ${pkg} from ${dirname(base)}`);
  }
}

function readPackage(dir: string): BundledPackage {
  const json = JSON.parse(readFileSync(join(dir, "package.json"), "utf8")) as {
    name?: unknown;
    version?: unknown;
    license?: unknown;
  };
  const name = typeof json.name === "string" ? json.name : dir;
  const version = typeof json.version === "string" ? json.version : "?";
  if (typeof json.license !== "string") {
    throw new Error(`${name}@${version}: package.json has no SPDX \`license\` field`);
  }
  const license = chooseLicense(json.license);
  if (!license) {
    throw new Error(
      `${name}@${version}: license ${json.license} is not accepted (${ACCEPTED.join(", ")}; ` +
        "web/vite/npm-notices.ts)",
    );
  }
  const texts = readdirSync(dir, { withFileTypes: true })
    .filter((f) => f.isFile() && LICENSE_FILE.test(f.name))
    .map((f) => f.name)
    .sort()
    .map((file) => {
      const full = readFileSync(join(dir, file), "utf8");
      const cut = full.search(BUNDLED_DEPS);
      return { file, text: (cut >= 0 ? full.slice(0, cut) : full).trim(), trimmed: cut >= 0 };
    });
  if (texts.length === 0) throw new Error(`${name}@${version}: no license file in ${dir}`);
  return { name, version, declared: json.license, license, texts };
}

/**
 * The accepted license a package is used under: its `license` if that is one, or the first
 * accepted alternative of an `A OR B` choice. Anything else (AND, WITH, nesting) isn't accepted
 * here and needs a look by hand.
 */
function chooseLicense(expr: string): string | undefined {
  const choices = expr
    .trim()
    .replace(/^\((.*)\)$/, "$1")
    .split(/\s+OR\s+/)
    .map((c) => c.trim());
  return ACCEPTED.find((a) => choices.includes(a));
}

const ESCAPES: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" };
const html = (s: string): string => s.replace(/[&<>"]/g, (c) => ESCAPES[c] ?? c);

/** The notices page's contents entry and section for the bundled packages. */
export function npmNotices(packages: readonly BundledPackage[]): { toc: string; body: string } {
  const rows = packages
    .map((p, i) => {
      const page = `https://www.npmjs.com/package/${p.name}/v/${p.version}`;
      return (
        `<tr><td><a href="${html(page)}">${html(p.name)}</a></td><td>${html(p.version)}</td>` +
        `<td>${html(p.declared)}</td><td><a href="#npm-${i}">${html(p.license)}</a></td></tr>`
      );
    })
    .join("\n");
  const texts = packages
    .map((p, i) => {
      const files = p.texts
        .map(({ file, text, trimmed }) => {
          const note = trimmed
            ? ` (up to its list of the package's own bundled dependencies, which don't ship here)`
            : "";
          return `<p><code>${html(file)}</code>${note}:</p>\n<pre>${html(text)}</pre>`;
        })
        .join("\n");
      return (
        `<section id="npm-${i}">\n<h3>${html(p.name)} ${html(p.version)}: ${html(p.license)}</h3>\n` +
        `${files}\n</section>`
      );
    })
    .join("\n\n");
  return {
    toc: `<li><a href="#npm">JavaScript packages in the web app</a></li>`,
    body: `
<h2 id="npm">JavaScript packages in the web app</h2>
<p>
  The npm packages with code in the web app's JavaScript, its page and its Web Worker, as the build
  bundled them. Build tools, which don't ship, are not listed. Where a package offers a choice of
  licenses, the last column names the one we use.
</p>
<table>
<thead><tr><th>Package</th><th>Version</th><th>Package's license</th><th>Used under</th></tr></thead>
<tbody>
${rows}
</tbody>
</table>

${texts}`,
  };
}
