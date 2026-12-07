import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import vm from 'node:vm';

async function load(path) {
  const source = await readFile(new URL(path, import.meta.url), 'utf8');
  const context = vm.createContext({ window: {} });
  const module = new vm.SourceTextModule(source, { context });
  const imports = new Map([...source.matchAll(/import\s*\{([^}]+)\}\s*from\s*['"]([^'"]+)['"]/g)].map((m) => [m[2], m[1].split(',').map((s) => s.trim())]));
  await module.link((specifier) => new vm.SyntheticModule(imports.get(specifier), function () {
    for (const name of imports.get(specifier)) this.setExport(name, () => null);
  }, { context }));
  await module.evaluate();
  return module.namespace;
}

test('Home counts the maps, buses and lines it knows, and none of what it does not know yet', async () => {
  const { libraryCounts } = await load('../ui/js/pages/home.js');
  const counts = libraryCounts({ maps: [{}, {}], vehicles: [{}, {}, {}], lines: { list: null } });
  assert.equal(JSON.stringify(counts.map(([, label, n]) => [label, n])), JSON.stringify([['Maps', 2], ['Buses', 3], ['Lines', null]]));
  assert.ok(libraryCounts({}).every(([, , n]) => n === null));
});
