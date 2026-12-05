// The alpha of every colour variable in the default mode of its collection, as a byte (0 to 255), by collection and name:
// `open-pencil variables` prints colours as #rrggbb, so `scripts/design.nu verify` reads the alpha from here.
const out = {};
for (const coll of figma.variables.getLocalVariableCollections()) {
  const m = {};
  for (const v of figma.variables.getLocalVariables()) {
    if (v.variableCollectionId !== coll.id || v.resolvedType !== 'COLOR') continue;
    const c = v.valuesByMode[coll.defaultModeId];
    if (c) m[v.name] = Math.round((c.a === undefined ? 1 : c.a) * 255);
  }
  out[coll.name] = m;
}
return JSON.stringify(out);
