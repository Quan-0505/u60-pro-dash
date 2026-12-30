#!/usr/bin/env node
// The M9 catalog has native-only entries. This generator only writes the historical preview.
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const root = path.resolve(__dirname, '..');
const context = vm.createContext({ window: { U60Appearance: { defaults: { accent: '#2563eb' } } } });
for (const file of ['catalog.js', 'catalog-apps.js']) {
  vm.runInContext(fs.readFileSync(path.join(root, 'preview', file), 'utf8'), context, { timeout: 1000 });
}
const { features } = context.window.U60Catalog;
const additions = JSON.parse(fs.readFileSync(path.join(root, 'assets/native-features.json'), 'utf8'));
const preview = "// Generated from assets/native-features.json.\n'use strict';\nwindow.U60Catalog.features.push(..." + JSON.stringify(additions.map(f=>({rows:[],fields:[],actions:[],apis:[],...f})),null,2) + ');\n';
const previewTarget=path.join(root,'preview','catalog-native.js');
const navigation = JSON.parse(fs.readFileSync(path.join(root, 'assets/navigation.json'), 'utf8'));
const {groups, features: native} = JSON.parse(fs.readFileSync(path.join(root, 'assets/catalog.json'), 'utf8'));
const entries = new Map(native.map(f => [f.id, f]));
const projected = [...features, ...additions];
const ids = new Set(projected.map(f => f.id));
if (entries.size !== native.length || ids.size !== projected.length ||
    ids.size !== Object.keys(navigation.features).length ||
    JSON.stringify(groups) !== JSON.stringify(navigation.groups))
  throw new Error('M9 catalog and navigation differ');
for (const id of ids) {
  const entry = entries.get(id), mapping = navigation.features[id];
  if (!entry || !mapping || Object.entries(mapping).some(([k, value]) => entry[k] !== value))
    throw new Error('Invalid navigation for ' + id);
}
const extra = native.filter(f => !ids.has(f.id));
if (extra.length !== 1 || extra[0].id !== 'wifi-master' || extra[0].group !== 'wifi')
  throw new Error('Unexpected native-only entry');
if (process.argv.includes('--check')) {
  if (fs.readFileSync(previewTarget, 'utf8').replace(/\r\n/g, '\n') !== preview)
    throw new Error('M9 preview is stale');
} else {
  fs.writeFileSync(previewTarget, preview);
}
console.log(`${groups.length} groups, ${native.length} M9 features, ${ids.size} preview entries`);
