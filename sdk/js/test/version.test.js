// This check can run without a simulator or an installed Python kit.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

test("the package is the wheel's version", () => {
  const pkg = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8"));
  const wheel = readFileSync(new URL("../../python/src/pai/_version.py", import.meta.url), "utf8").match(/^__version__ = "([^"]+)"$/m)[1];
  const readme = readFileSync(new URL("../README.md", import.meta.url), "utf8");
  assert.ok(readme.split("\n").includes(`npm install ${pkg.name}@${pkg.version}`));
  const tarball = pkg.name.slice(1).replace("/", "-") + "-" + pkg.version + ".tgz";
  assert.ok(readme.split("\n").includes(`npm install ./${tarball}`));
  // PEP 440 spells a release candidate 1.2.3rc1, npm spells it 1.2.3-rc.1.
  assert.equal(pkg.version, wheel.replace(/rc(\d+)$/, "-rc.$1"));
});
