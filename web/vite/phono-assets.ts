// Serves the two files the app fetches that Vite doesn't build: the data file and the engine
// package's third-party notices (the .wasm's crates and phono.bin's data). `dev` serves both from
// where mise writes them; `build` copies the notices
// into dist/, with the npm packages the build bundled added (npm-notices.ts), and `preview` serves
// phono.bin and leaves the notices to dist/. phono.bin stays out of dist/: the deploy adds it from
// a phono-data release (docs/RELEASES.md).

import { createReadStream, existsSync, readFileSync, statSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { pipeline } from "node:stream";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";
import { type BundledModules, npmNotices } from "./npm-notices.ts";

const REPO = fileURLToPath(new URL("../../", import.meta.url));
const NOTICES = "third-party-notices.html";

/**
 * Where the engine package's `exports` put a file. Read from its package.json rather than
 * resolved, so a missing dist/ gets the 404 with its fix instead of failing the config.
 */
function packageFile(subpath: string): string {
  const manifest = createRequire(import.meta.url).resolve("phonocompressor/package.json");
  const { exports } = JSON.parse(readFileSync(manifest, "utf8")) as {
    exports?: Record<string, unknown>;
  };
  const target = exports?.[`./${subpath}`];
  if (typeof target !== "string") throw new Error(`phonocompressor doesn't export ./${subpath}`);
  return join(dirname(manifest), target);
}
// Where notices.mjs leaves room for the bundled npm packages: in the contents and after the crates.
const TOC_MARK = "<!-- web-app:toc -->";
const BODY_MARK = "<!-- web-app:body -->";

/** Each served file: its URL name, where it is on disk, its type and how to make it. */
const FILES = [
  {
    name: "phono.bin",
    path: `${REPO}data/generated/phono.bin`,
    type: "application/octet-stream",
    fix: "run `mise run data`",
  },
  {
    name: NOTICES,
    path: packageFile(NOTICES),
    type: "text/html; charset=utf-8",
    fix: "run `mise run //packages/phonocompressor:build`",
  },
] as const;

type Next = (err?: unknown) => void;
type Middleware = (req: IncomingMessage, res: ServerResponse, next: Next) => void;

/**
 * Connect middleware: answers a request for one of `files` under any base path, else passes it on.
 * `preview` passes only phono.bin, so it serves the notices the build copied into dist/.
 */
const serveFiles =
  (files: readonly (typeof FILES)[number][]): Middleware =>
  (req, res, next) => {
    const path = new URL(req.url ?? "/", "http://localhost").pathname;
    const file = files.find((f) => path.endsWith(`/${f.name}`));
    if (!file || (req.method !== "GET" && req.method !== "HEAD")) return next();
    if (!existsSync(file.path)) {
      res.writeHead(404, { "Content-Type": "text/plain; charset=utf-8" });
      res.end(`${file.path} not found; ${file.fix}\n`);
      return;
    }
    res.writeHead(200, {
      "Content-Type": file.type,
      "Content-Length": statSync(file.path).size,
      "Cache-Control": "no-store",
    });
    if (req.method === "HEAD") {
      res.end();
      return;
    }
    // The file can vanish or change between the checks above and the read (`mise run data`).
    pipeline(createReadStream(file.path), res, (err) => {
      if (err) res.destroy(err);
    });
  };

/** Warns at start-up about each missing file, with the command that makes it. */
function warnMissing(warn: (msg: string) => void): void {
  for (const f of FILES) {
    if (!existsSync(f.path)) warn(`phono-assets: ${f.path} not found; ${f.fix}`);
  }
}

/** Puts `html` where `mark` is in `page`, which must hold it exactly once. */
function fill(page: string, mark: string, html: string): string {
  const parts = page.split(mark);
  if (parts.length !== 2) {
    throw new Error(`${NOTICES} holds ${mark} ${parts.length - 1} times, not once`);
  }
  return parts.join(html);
}

/** `modules` collects what the build bundled; its `workerPlugin()` goes in `worker.plugins`. */
export function phonoAssets(modules: BundledModules): Plugin {
  return {
    name: "phono-assets",
    buildStart() {
      modules.reset();
    },
    configureServer(server) {
      warnMissing((msg) => server.config.logger.warn(msg));
      server.middlewares.use(serveFiles(FILES));
    },
    configurePreviewServer(server) {
      warnMissing((msg) => server.config.logger.warn(msg));
      server.middlewares.use(serveFiles(FILES.filter((f) => f.name !== NOTICES)));
    },
    generateBundle(_options, bundle) {
      const notices = FILES[1];
      if (!existsSync(notices.path)) this.error(`${notices.path} not found; ${notices.fix}`);
      let page: string;
      try {
        modules.checkWorkers(bundle);
        modules.add(bundle);
        const npm = npmNotices(modules.packages());
        page = readFileSync(notices.path, "utf8");
        page = fill(fill(page, TOC_MARK, npm.toc), BODY_MARK, npm.body);
      } catch (e) {
        this.error(`third-party notices: ${e instanceof Error ? e.message : String(e)}`);
      }
      this.emitFile({ type: "asset", fileName: NOTICES, source: page });
    },
  };
}
