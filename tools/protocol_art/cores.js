import * as T from 'three'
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
const ink = '#1a242d',
  dark = '#303e4b',
  steel = '#5b7182',
  pearl = '#e5eee9',
  gold = '#d68032',
  cream = '#f0c989',
  stone = '#59526c',
  obsidian = '#292539'
export function core(i) {
  const root = group(),
    spin = group(root),
    glow = '+' + accents[i],
    parts = []
  root.name = ['Relay', 'Prism', 'Gate'][i]
  function layer(name, y) {
    const g = group(root)
    g.name = name
    parts.push([g, y])
    return g
  }
  const base = layer('Base', 0),
    body = layer('Housing', 0.42),
    cap = layer('Cover', 0.89)
  function block(g, c, y, w, h, d = w) {
    return box(g, c, 0, y, 0, w, h, d)
  }
  function sides(g, f) {
    for (let j = 0; j < 4; j++) {
      const a = group(g)
      a.rotation.y = (j * Math.PI) / 2
      f(a, j)
    }
  }
  if (i === 0) {
    block(base, ink, 0.09, 0.9, 0.18)
    block(base, steel, 0.18, 0.98, 0.07)
    block(body, dark, 0.5, 0.86, 0.58)
    for (let y of [0.27, 0.74]) {
      block(body, ink, y, 0.92, 0.075)
      block(body, gold, y + 0.01, 0.935, 0.028)
    }
    sides(body, (a) => {
      box(a, steel, 0, 0.49, 0.434, 0.57, 0.38, 0.04)
      box(a, ink, 0, 0.49, 0.46, 0.52, 0.33, 0.03)
      for (let n = -3; n <= 3; n++) box(a, n === 0 || n === 1 ? glow : '#806142', n * 0.063, 0.49, 0.48, 0.037, 0.21, 0.014)
      for (let s of [-1, 1]) {
        box(a, gold, s * 0.388, 0.49, 0.441, 0.138, 0.55, 0.08)
        for (let y of [0.33, 0.65]) box(a, dark, s * 0.388, y, 0.488, 0.05, 0.05, 0.02)
      }
    })
    block(cap, ink, 0.83, 0.98, 0.113)
    block(cap, gold, 0.908, 0.91, 0.069)
    block(cap, dark, 0.954, 0.65, 0.044)
    block(cap, ink, 0.977, 0.49, 0.02)
    block(cap, glow, 0.99, 0.33, 0.01)
    block(cap, cream, 0.996, 0.19, 0.008)
    sides(cap, (a) => {
      for (let x of [-0.22, -0.11, 0, 0.11, 0.22]) box(a, ink, x, 0.945, 0.393, 0.058, 0.012, 0.105).rotation.y = 0.39
    })
  } else if (i === 1) {
    block(base, ink, 0.068, 0.95, 0.136)
    block(base, steel, 0.155, 0.98, 0.046)
    block(base, pearl, 0.208, 0.915, 0.081)
    block(base, ink, 0.265, 0.62, 0.05)
    sides(base, (a) => box(a, glow, 0, 0.111, 0.481, 0.48, 0.031, 0.016))
    block(base, glow, 0.3, 0.391, 0.028)
    block(base, dark, 0.324, 0.276, 0.027)
    sides(body, (a) => {
      box(a, dark, 0.378, 0.475, 0.379, 0.157, 0.53, 0.16)
      box(a, pearl, 0.378, 0.459, 0.427, 0.168, 0.45, 0.102)
      box(a, pearl, 0.428, 0.459, 0.366, 0.091, 0.45, 0.116)
      box(a, ink, 0.385, 0.657, 0.479, 0.1, 0.041, 0.012)
      box(a, glow, 0.295, 0.472, 0.302, 0.038, 0.431, 0.038)
    })
    sides(cap, (a) => {
      box(a, ink, 0, 0.763, 0.372, 0.904, 0.083, 0.16)
      box(a, pearl, 0, 0.858, 0.38, 0.963, 0.115, 0.203)
      box(a, steel, 0.376, 0.93, 0.378, 0.19, 0.04, 0.19)
      box(a, glow, 0.376, 0.954, 0.378, 0.089, 0.012, 0.089)
      box(a, dark, 0, 0.859, 0.483, 0.29, 0.079, 0.012)
      box(a, glow, 0, 0.859, 0.492, 0.19, 0.034, 0.012)
    })
    spin.position.y = 0.528
    const gem = group(spin)
    gem.rotation.set(0.61, 0, 0.785)
    block(gem, glow, 0, 0.207, 0.207)
    for (let i = 0; i < 3; i++)
      for (let s of [-1, 1]) {
        const p = block(gem, '+#bcffff', 0, 0.088, 0.088)
        p.position.setComponent(i, s * 0.068)
      }
  } else {
    block(base, obsidian, 0.1, 2.75, 0.2)
    block(base, stone, 0.25, 2.38, 0.11)
    block(base, obsidian, 0.33, 1.96, 0.075)
    block(base, glow, 0.376, 0.72, 0.017)
    for (let s of [-1, 1]) {
      box(body, obsidian, 1.01 * s, 1.14, 0, 0.414, 1.76, 0.686)
      box(body, stone, 1.01 * s, 1.12, 0, 0.45, 1.14, 0.75)
      for (let z of [-1, 1]) {
        box(body, obsidian, s * 1.01, 1.14, z * 0.382, 0.215, 1.024, 0.052)
        box(body, glow, s * 1.01, 1.14, z * 0.41, 0.066, 0.72, 0.017)
        for (let y of [0.45, 1.84]) box(body, '#ab8968', s * 1.01, y, z * 0.375, 0.502, 0.078, 0.08)
      }
      for (let z of [-1, 1]) {
        box(base, stone, s * 1.167, 0.29, z * 1.167, 0.39, 0.56, 0.39)
        box(base, obsidian, s * 1.167, 0.598, z * 1.167, 0.425, 0.093, 0.425)
        box(base, glow, s * 1.167, 0.666, z * 1.167, 0.212, 0.046, 0.212)
      }
    }
    block(cap, stone, 2.084, 2.64, 0.197, 0.84)
    block(cap, obsidian, 2.226, 2.37, 0.09, 0.72)
    block(cap, '#ab8968', 2.293, 1.62, 0.056, 0.56)
    box(cap, glow, 0, 2.08, 0.441, 0.245, 0.245, 0.073).rotation.z = 0.785
    spin.position.y = 1.186
    const ring = group(spin)
    ring.rotation.z = Math.PI / 4
    for (let j = 0; j < 4; j++) {
      const g = group(ring)
      g.rotation.z = (j * Math.PI) / 2
      box(g, obsidian, 0, 0.445, 0, 0.973, 0.118, 0.283)
      box(g, glow, 0, 0.445, 0, 0.782, 0.069, 0.295)
      box(g, '#c8a07a', 0.447, 0.445, 0, 0.194, 0.194, 0.32)
    }
    block(ring, glow, 0, 0.343, 0.343)
    block(ring, '+#f6daff', 0, 0.171, 0.171, 0.353)
  }
  spin.name = 'Emitter'
  return { root, spin, parts }
}
