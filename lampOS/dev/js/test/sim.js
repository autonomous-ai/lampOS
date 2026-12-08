// The simulated lamp for the tests: the kit's own `lm sim --fast` (python -m lamp sim), started on a
// free port and stopped after. LAMP_PYTHON names the Python that has the kit installed.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

export async function startSim() {
  const python = process.env.LAMP_PYTHON ?? "python3";
  const child = spawn(python, ["-m", "lamp", "sim", "--fast", "--json"], { stdio: ["ignore", "pipe", "pipe"] });
  let stderr = "";
  child.stderr.on("data", (chunk) => { stderr += chunk; });
  const lines = createInterface({ input: child.stdout });
  const at = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`lm sim gave no address in 30 s: ${stderr}`)), 30000);
    child.once("exit", (code) => { clearTimeout(timer); reject(new Error(`lm sim ended (${code}): ${stderr}`)); });
    lines.once("line", (line) => { clearTimeout(timer); resolve(JSON.parse(line).lamp); });
  });
  return {
    at,
    stop: () => new Promise((resolve) => {
      if (child.exitCode !== null) return resolve();
      child.once("exit", resolve);
      child.kill("SIGINT");
    }),
  };
}
