// Vitest 5 on Windows loads itself twice (and every suite fails with
// "Cannot read properties of undefined (reading 'config')") when the working
// directory has a lowercase drive letter, which VS Code terminals use (c:\...).
// Re-run it from the same directory with an uppercase drive letter.
// Both the cwd and the path vitest is started from must use the uppercase letter.
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

const cwd = process.cwd().replace(/^[a-z]:/, (d) => d.toUpperCase());
const bin = join(cwd, 'node_modules', 'vitest', 'vitest.mjs');
const r = spawnSync(process.execPath, [bin, ...process.argv.slice(2)], { cwd, stdio: 'inherit' });
process.exit(r.status ?? 1);
