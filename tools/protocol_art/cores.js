import * as T from 'three'
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js'
export const accents = ['#ffab38', '#35edff', '#c38aff']
export const group = (parent, x = 0, y = 0, z = 0) => {
  const g = new T.Group()
  parent?.add(g)
  g.position.set(x, y, z)
  return g
}
const cube = new T.BoxGeometry(),
  materials = new Map()
export function box(parent, col, x, y, z, w, h, d) {
  if (typeof col === 'string') {
    if (!materials.has(col)) {
      const light = col.startsWith('+'),
        color = light ? col.slice(1) : col
      materials.set(
        col,
        new T.MeshStandardMaterial({
          color,
          roughness: 0.77,
          metalness: light ? 0 : 0.13,
          emissive: light ? color : 0,
          emissiveIntensity: light ? 0.95 : 0,
        }),
      )
    }
    col = materials.get(col)
  }
  const m = new T.Mesh(cube, col)
  m.scale.set(w, h, d)
  m.position.set(x, y, z)
  parent.add(m)
  m.castShadow = m.receiveShadow = true
  return m
}
const black = '#101618',
  graphite = '#2a3033',
  steel = '#576165',
  silver = '#a2a9a8'
const led = '+#65e3ed'
export function core(i) {
  const root = group()
  root.name = ['Seam', 'Column', 'Socket'][i]
  // Coordinates are in blocks, with the front on +Z and the ground at Y = 0.
  function panel(c, x, y, z, w, h, d) {
    const mesh = box(root, c, x, y, z, w, h, d)
    mesh.geometry = new RoundedBoxGeometry(w, h, d, 1, 0.009)
    mesh.scale.setScalar(1)
  }
  const signs = [-1, 1]
  panel(black, 0, 0.04, 0, 0.93, 0.08, 0.93)
  if (i === 0) {
    panel(graphite, 0, 0.376, 0, 0.996, 0.602, 0.996)
    panel(black, 0, 0.716, 0, 0.958, 0.096, 0.958)
    box(root, led, 0, 0.716, 0, 0.968, 0.013, 0.968)
    panel('#394044', 0, 0.87, 0, 1, 0.244, 1)
    for (const s of signs) {
      for (let j = 0; j < 3; j++) box(root, black, 0.499 * s, 0.178 + j * 0.034, 0, 0.002, 0.012, 0.68)
    }
    panel(graphite, 0, 0.996, 0, 0.49, 0.008, 0.49)
  } else if (i === 1) {
    panel(black, 0, 0.528, 0, 0.96, 0.914, 0.96)
    panel('#c4c4ba', -0.159, 0.538, 0, 0.682, 0.924, 0.996)
    panel('#b3b5af', 0.413, 0.538, 0, 0.174, 0.924, 1)
    box(root, led, 0.254, 0.71, 0.483, 0.021, 0.382, 0.006)
    box(root, led, 0.254, 0.987, 0.279, 0.021, 0.004, 0.361)
    for (let j = 0; j < 3; j++) box(root, steel, 0.254, 0.23 + j * 0.049, 0.483, 0.068, 0.013, 0.006)
    for (let j = 0; j < 10; j++) box(root, black, -0.411 + j * 0.027, 0.174, 0.499, 0.012, 0.067, 0.002)
  } else {
    panel(steel, 0, 0.529, -0.077, 0.996, 0.906, 0.846)
    panel(black, 0, 0.524, 0.384, 0.97, 0.899, 0.108)
    for (const s of signs) {
      panel(silver, 0, 0.534 + s * 0.373, 0.416, 1, 0.186, 0.168)
      panel(silver, s * 0.407, 0.534, 0.416, 0.186, 0.54, 0.168)
      for (let j = 0; j < 5; j++) box(root, graphite, s * 0.499, 0.53, -0.391 + j * 0.044, 0.002, 0.595, 0.019)
    }
    panel(graphite, 0, 0.534, 0.451, 0.48, 0.48, 0.05)
    box(root, led, 0, 0.534, 0.479, 0.232, 0.232, 0.006)
    box(root, black, 0, 0.534, 0.483, 0.204, 0.204, 0.002)
  }
  return root
}
