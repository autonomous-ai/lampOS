// The simulated robot for the tests: the kit's own `pai sim --fast` (python -m pai sim), started on a
// free port and stopped after. PAI_PYTHON names the Python that has the kit installed.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";

export async function startSim() {
  const python = process.env.PAI_PYTHON ?? "python3";
  const child = spawn(python, ["-m", "pai", "sim", "--fast", "--json"], { stdio: ["ignore", "pipe", "pipe"] });
  let stderr = "";
  child.stderr.on("data", (chunk) => { stderr += chunk; });
  const lines = createInterface({ input: child.stdout });
  const at = await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`pai sim gave no address in 30 s: ${stderr}`)), 30000);
    child.once("exit", (code) => { clearTimeout(timer); reject(new Error(`pai sim ended (${code}): ${stderr}`)); });
    lines.once("line", (line) => {
      clearTimeout(timer);
      try {
        const { robot } = JSON.parse(line);
        if (typeof robot !== "string" || !robot) throw new Error("pai sim did not provide a robot address");
        resolve(robot);
      } catch (error) {
        child.kill();
        reject(error);
      }
    });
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
