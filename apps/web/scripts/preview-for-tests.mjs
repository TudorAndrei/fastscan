// Runs `vite preview` for the Playwright tests and stops it when Playwright stops.
//
// Playwright stops its web server only when it exits normally. When a hook runner kills
// Playwright (for example hk after another step fails), the server stays alive and holds the
// port, and the next run fails with "already used". This script checks its parent process and
// stops the server when the parent is gone.
import { spawn } from "node:child_process";

const parent = process.ppid;
// The vite binary directly, so that a signal goes to the server and not to a pnpm wrapper.
const server = spawn("node_modules/.bin/vite", ["preview", ...process.argv.slice(2)], {
  stdio: "inherit",
});

function stop() {
  server.kill("SIGTERM");
  process.exit(0);
}

const watch = setInterval(() => {
  if (process.ppid !== parent) stop();
}, 500);

server.on("exit", (code) => {
  clearInterval(watch);
  process.exit(code ?? 1);
});
process.on("SIGTERM", stop);
process.on("SIGINT", stop);
