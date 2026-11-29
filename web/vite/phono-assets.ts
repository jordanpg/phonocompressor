// Serves the two files the app fetches that Vite doesn't build: the data file and the binding's
// third-party notices. `dev` and `preview` serve both from where mise writes them; `build` copies
// the notices into dist/. phono.bin stays out of dist/: the deploy adds it from a phono-data
// release (docs/RELEASES.md).

import { createReadStream, existsSync, readFileSync, statSync } from "node:fs";
import type { IncomingMessage, ServerResponse } from "node:http";
import { fileURLToPath } from "node:url";
import type { Plugin } from "vite";

const REPO = fileURLToPath(new URL("../../", import.meta.url));
const NOTICES = "third-party-notices.html";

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
    path: `${REPO}target/wasm-pkg/${NOTICES}`,
    type: "text/html; charset=utf-8",
    fix: "run `mise run //crates/wasm:build`",
  },
] as const;

type Next = (err?: unknown) => void;

/** Connect middleware: answers a request for one of FILES under any base path, else passes it on. */
function serveFiles(req: IncomingMessage, res: ServerResponse, next: Next): void {
  const path = new URL(req.url ?? "/", "http://localhost").pathname;
  const file = FILES.find((f) => path.endsWith(`/${f.name}`));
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
  createReadStream(file.path).pipe(res);
}

/** Warns at start-up about each missing file, with the command that makes it. */
function warnMissing(warn: (msg: string) => void): void {
  for (const f of FILES) {
    if (!existsSync(f.path)) warn(`phono-assets: ${f.path} not found; ${f.fix}`);
  }
}

export function phonoAssets(): Plugin {
  return {
    name: "phono-assets",
    configureServer(server) {
      warnMissing((msg) => server.config.logger.warn(msg));
      server.middlewares.use(serveFiles);
    },
    configurePreviewServer(server) {
      warnMissing((msg) => server.config.logger.warn(msg));
      server.middlewares.use(serveFiles);
    },
    generateBundle() {
      const notices = FILES[1];
      if (!existsSync(notices.path)) this.error(`${notices.path} not found; ${notices.fix}`);
      this.emitFile({ type: "asset", fileName: NOTICES, source: readFileSync(notices.path) });
    },
  };
}
