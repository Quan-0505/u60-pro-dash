#!/usr/bin/env node
// The device consumes assets/catalog.json directly. Do not rebuild it from the older preview.
'use strict';
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const root = path.resolve(__dirname, '..');
const read = name => fs.readFileSync(path.join(root, name), 'utf8').replace(/\r\n/g, '\n');
const { groups, features } = JSON.parse(read('assets/catalog.json'));
const ids = new Set(features.map(f => f.id));
const model = JSON.parse(read('supplement/design/product-ui/src/features.json'));
const required = new Set([...model.map(f => f.id), 'wifi-master', 'mobile-modes', 'quick-controls']);
if (features.length !== ids.size || ids.size !== required.size || [...required].some(id => !ids.has(id)))
  throw new Error('Missing, duplicated or unknown 5.15 feature');

const context = vm.createContext({ window: { U60Appearance: { defaults: { accent: '#2563eb' } } } });
for (const file of ['catalog.js', 'catalog-apps.js'])
  vm.runInContext(read('preview/' + file), context, { timeout: 1000 });
const existing = context.window.U60Catalog.features;
const original = new Set(existing.map(f => f.id));
if (original.size !== existing.length || [...original].some(id => !ids.has(id)))
  throw new Error('Obsolete preview entry');

// The browser preview groups these pages under a different parent.
const previewMap = {
  'proxy-service': {title: '运行与配置'},
  wireguard: {group: 'vpn-services'},
  'screen-lock': {group: 'system'},
};
const additions = features.filter(f => !original.has(f.id)).map(f => ({...f, ...previewMap[f.id]}));
const navigation = {groups, features: Object.fromEntries(features.map(({id, group, title}) =>
  [id, ['power-save', 'proxy-service'].includes(id) ? {group, title} : {group}]))};
const json = data => JSON.stringify(data, null, 2);
const preview = "// Generated from assets/catalog.json.\n'use strict';\n" +
  'window.U60Catalog.features.push(...' +
  json(additions.map(f => ({ rows: [], fields: [], actions: [], apis: [], ...f }))) + ');\n';
vm.runInContext(preview, context, { timeout: 1000 });
for (const feature of context.window.U60Catalog.features) {
  for (const name of ['rows', 'fields', 'actions', 'apis']) {
    if (!Array.isArray(feature[name])) throw new Error(`Missing preview ${name} for ${feature.id}`);
  }
}
for (const [name, output] of [
  ['assets/native-features.json', json(additions) + '\n'],
  ['assets/navigation.json', json(navigation) + '\n'],
  ['preview/catalog-native.js', preview],
]) {
  if (process.argv.includes('--check')) {
    if (read(name) !== output) throw new Error('Stale ' + name + '. Run ./xtask generate');
  } else {
    fs.writeFileSync(path.join(root, name), output);
  }
}
console.log(groups.length + ' groups, ' + ids.size + ' screen features');
