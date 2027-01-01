// G05/11.5 local helper: run autov-approve in a real PTY and type CONFIRM.
// node-pty is a local experiment tool dependency (target/), not a Base dependency.
const path = require("node:path");

const ptyPath =
  process.env.G05_NODE_PTY ||
  path.resolve(__dirname, "../../target/g05-pty/node_modules/node-pty");
let pty;
try {
  pty = require(ptyPath);
} catch (error) {
  console.error(
    `cannot load node-pty from ${ptyPath}; install it under target/ or set G05_NODE_PTY: ${error.message}`,
  );
  process.exit(2);
}

const [command, ...args] = process.argv.slice(2);
if (!command) {
  console.error("usage: node pty-run.cjs <autov-approve> [args...]");
  process.exit(2);
}

let output = "";
let confirmed = false;
let finishing = false;
const child = pty.spawn(command, args, {
  name: "xterm-color",
  cols: 240,
  rows: 60,
  cwd: process.cwd(),
  env: process.env,
});

function finish(code) {
  try {
    child.kill();
  } catch {
    // The PTY child may already be gone.
  }
  process.exitCode = code;
  setTimeout(() => process.exit(code), 50);
}

child.onData((data) => {
  output += data;
  process.stdout.write(data);
  if (!confirmed && output.includes("Type CONFIRM to")) {
    confirmed = true;
    child.write("CONFIRM\r");
  }
  const completed =
    output.includes("Registered ") ||
    output.includes("Import plan:") ||
    output.includes(" lifecycle=");
  const failed =
    output.includes("approval was not confirmed") ||
    output.includes("autov-approve:");
  if (confirmed && !finishing && (completed || failed)) {
    finishing = true;
    setTimeout(() => finish(completed && !failed ? 0 : 1), 400);
  }
});

child.onExit(({ exitCode }) => {
  if (!finishing) {
    process.exitCode = confirmed && exitCode === 0 ? 0 : exitCode || 3;
  }
});
