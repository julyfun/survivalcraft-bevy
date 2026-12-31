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
function material(col) {
  if (typeof col !== 'string') return col
  if (materials.has(col)) return materials.get(col)
  const light = col.startsWith('+')
  const color = light ? col.slice(1) : col
  const mat = new T.MeshStandardMaterial({
    color,
    roughness: 0.77,
    metalness: light ? 0 : 0.13,
    emissive: light ? color : 0,
    emissiveIntensity: light ? 0.95 : 0,
  })
  materials.set(col, mat)
  return mat
}
export function box(parent, col, x, y, z, w, h, d) {
  const m = part(parent, cube, col, x, y, z)
  m.scale.set(w, h, d)
  return m
}

const ink = '#111719',
  graphite = '#2a3034',
  alloy = '#657176',
  trim = '#abb4b5',
  led = '+#6ddbdd'
const glass = new T.MeshStandardMaterial({
  color: '#324c56',
  roughness: 0.15,
  transparent: true,
  opacity: 0.22,
  depthWrite: false,
})
// A soft strip reflection travels across the pane as the viewer moves.
glass.onBeforeCompile = (shader) => {
  shader.fragmentShader = shader.fragmentShader.replace(
    '#include <opaque_fragment>',
    `
    vec3 v=normalize(vViewPosition);
    vec3 r=inverseTransformDirection(reflect(-v,normal),viewMatrix);
    float u=abs(r.x*.88+r.y*.45);
    float band=smoothstep(.56,.574,u)*(1.-smoothstep(.58,.725,u));
    float sky=smoothstep(-.7,.05,r.y);
    float edge=pow(1.-max(dot(v,normal),0.),3.);
    float exposure=clamp(length(outgoingLight)*9.,.16,1.);
    outgoingLight+=vec3(.44,.60,.73)*exposure*(.72*band+.28*sky+.8*edge);
    diffuseColor.a+=.065*band+.38*edge;
    #include <opaque_fragment>
  `,
  )
}

function part(parent, geometry, color, x, y, z) {
  const m = new T.Mesh(geometry, material(color))
  m.position.set(x, y, z)
  parent.add(m)
  m.castShadow = m.receiveShadow = true
  return m
}

function fan(parent, x, y, z, r) {
  const g = group(parent, x, y, z)
  g.scale.setScalar(r)
  part(g, new T.CircleGeometry(1, 32), '#0a1013', 0, 0, 0)
  part(g, new T.RingGeometry(0.95, 1, 32), alloy, 0, 0, 0.008)
  const rotor = group(g, 0, 0, 0.024)
  rotor.name = 'Fan'
  const blade = new T.Shape()
  blade.moveTo(0.18, 0)
  blade.quadraticCurveTo(0.5, -0.22, 0.87, -0.15)
  blade.lineTo(0.91, 0.13)
  blade.quadraticCurveTo(0.54, 0.08, 0.18, 0.15)
  const geo = new T.ShapeGeometry(blade, 4)
  for (let j = 0; j < 9; j++) part(rotor, geo, '#485359', 0, 0, 0).rotation.z = (j * Math.PI * 2) / 9
  part(g, new T.CircleGeometry(0.27, 20), graphite, 0, 0, 0.045)
  part(g, new T.CircleGeometry(0.17, 20), alloy, 0, 0, 0.05)
}

export function core(i) {
  const root = group()
  root.name = ['Rack', 'Panorama', 'Vertical'][i]
  const open = i === 1,
    vertical = i === 2
  const shell = open ? '#b1b6b4' : vertical ? '#475359' : graphite
  const panel = (c, x, y, z, w, h, d) => part(root, new RoundedBoxGeometry(w, h, d, 1, 0.008), c, x, y, z)
  const block = (...args) => box(root, ...args)
  const signs = [-1, 1]
  // One metre case. Front and optional side glass sit inside the edge of the covers.
  panel(ink, 0, 0.027, 0, 0.935, 0.054, 0.935)
  panel(shell, 0, 0.107, -0.002, 1, 0.118, 0.996)
  panel(shell, 0, 0.949, 0, 1, 0.098, 1)
  block(ink, 0, 0.53, -0.462, 0.984, 0.76, 0.072)
  block(graphite, -0.47, 0.53, 0, 0.054, 0.75, 0.966)
  const pane = (x, z, angle) => {
    const m = part(root, new T.PlaneGeometry(0.954, 0.735), glass, x, 0.533, z)
    m.rotation.y = angle
    m.castShadow = m.receiveShadow = false
    m.name = 'Glass'
  }
  pane(0, 0.491, 0)
  if (open) pane(0.491, 0, Math.PI / 2)
  else {
    panel(shell, 0.47, 0.532, 0, 0.056, 0.74, 0.976)
    for (let j = 0; j < 14; j++) block(ink, 0.499, 0.532, -0.347 + j * 0.031, 0.002, 0.516, 0.015)
  }
  for (const s of signs) {
    block(ink, 0.471 * s, 0.533, 0.465, 0.046, 0.744, 0.05)
    for (const y of [0.19, 0.875]) block(alloy, 0.464 * s, y, 0.493, 0.013, 0.013, 0.005)
  }
  for (let j = 0; j < 8; j++) block(ink, 0, 0.999, -0.365 + j * 0.04, 0.654, 0.002, 0.012)
  block(ink, 0, 0.111, 0.4975, 0.864, 0.032, 0.003)
  block(led, -0.285, 0.111, 0.4995, 0.24, 0.011, 0.001)
  block(trim, 0.389, 0.111, 0.4995, 0.045, 0.011, 0.001)
  // Power rail and card carriers.
  block(ink, 0, 0.536, -0.23, 0.871, 0.711, 0.39)
  for (let j = 0; j < 5; j++) block(alloy, -0.35 + j * 0.17, 0.53, -0.031, 0.012, 0.686, 0.011)
  if (vertical) {
    for (const s of signs) {
      const x = s * 0.199
      panel(ink, x, 0.533, 0.174, 0.366, 0.677, 0.383)
      panel(alloy, x, 0.533, 0.373, 0.351, 0.662, 0.026)
      for (const y of [0.389, 0.683]) fan(root, x, y, 0.388, 0.142)
      block(led, x, 0.237, 0.389, 0.105, 0.01, 0.006)
      for (let j = 0; j < 3; j++) block('#a26c46', x + 0.174 * s, 0.536, 0.113 + j * 0.048, 0.044, 0.53, 0.02)
    }
  } else {
    const count = open ? 3 : 4
    for (let j = 0; j < count; j++) {
      const y = 0.53 + (j - (count - 1) / 2) * (open ? 0.231 : 0.175)
      panel(ink, -0.046, y, 0.151, 0.72, 0.139, 0.398)
      block('#49615b', -0.046, y + 0.065, 0.159, 0.71, 0.008, 0.408)
      block(open ? trim : alloy, -0.046, y + 0.042, 0.353, 0.718, 0.034, 0.026)
      block(graphite, -0.046, y - 0.045, 0.352, 0.718, 0.028, 0.028)
      for (let f = 0; f < 18; f++) block('#849295', -0.178 + f * 0.02, y, 0.352, 0.009, 0.056, 0.012)
      block(led, -0.307, y, 0.353, 0.117, 0.011, 0.009)
      block(ink, 0.221, y, 0.36, 0.071, 0.07, 0.07)
      for (const dy of [-0.012, 0.012]) {
        const line = new T.CubicBezierCurve3(
          new T.Vector3(0.22, y + dy, 0.39),
          new T.Vector3(0.24, y + dy, 0.487),
          new T.Vector3(0.417, y + dy - 0.018, 0.454),
          new T.Vector3(0.408, y + dy - 0.07, 0.263),
        )
        part(root, new T.TubeGeometry(line, 12, 0.011, 6, false), alloy, 0, 0, 0)
      }
    }
    block(graphite, 0.388, 0.534, 0.204, 0.098, 0.722, 0.142)
    if (open) {
      const side = group(root, 0.44, 0.534, -0.206)
      side.rotation.y = Math.PI / 2
      for (const s of signs) fan(side, 0, s * 0.173, 0, 0.157)
    }
  }
  return root
}
