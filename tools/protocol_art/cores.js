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
  trim = '#abb4b5'
const glass = new T.MeshStandardMaterial({
  color: '#324c56',
  roughness: 0.15,
  transparent: true,
  opacity: 0.16,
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
    outgoingLight+=vec3(.44,.60,.73)*exposure*(.46*band+.21*sky+.72*edge);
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

// All cabinet parts are laid out in millimetres. Local +Z faces the glass.
const signs = [-1, 1],
  quarter = Math.PI / 2,
  rubber = '#15181b'
const unit = 44.45
const block = (g, c, x, y, z, w, h, d) =>
  part(g, new RoundedBoxGeometry(w, h, d, 1, Math.min(2.5, w / 4, h / 4, d / 4)), c, x, y, z)
const pin = (g, c, x, y, z, r, h) => part(g, new T.CylinderGeometry(r, r, h, 16), c, x, y, z)
function stud(g, c, x, y, z, r, h) {
  pin(g, c, x, y, z, r, h).rotation.x = quarter
}
function wire(g, c, r, ...points) {
  const path = new T.CatmullRomCurve3(points.map((p) => new T.Vector3(...p)))
  part(g, new T.TubeGeometry(path, 20, r, 6, false), c, 0, 0, 0)
}
function pane(g, x, y, z, w, h) {
  const m = part(g, new T.PlaneGeometry(w, h), glass, x, y, z)
  m.renderOrder = 1
  m.castShadow = m.receiveShadow = false
  m.name = 'TemperedGlass'
}
function planeAt(g, x, y, z, angle) {
  const side = group(g, x, y, z)
  side.rotation.y = angle
  return side
}
// Two staggered rows of punched holes per tile.
const perforations = document.createElement('canvas')
perforations.width = 64
perforations.height = 112
const ctx = perforations.getContext('2d')
ctx.fillStyle = 'white'
ctx.fillRect(0, 0, 64, 112)
ctx.globalCompositeOperation = 'destination-out'
for (const [x, y] of [
  [16, 28],
  [80, 28],
  [-16, 84],
  [48, 84],
]) {
  ctx.beginPath()
  ctx.arc(x, y, 26, 0, Math.PI * 2)
  ctx.fill()
}
function grille(g, x, y, z, w, h) {
  const key = 'mesh'
  if (!materials.has(key)) {
    const map = new T.CanvasTexture(perforations)
    map.wrapS = map.wrapT = T.RepeatWrapping
    // Keep the fans visible when the perforations shrink below a pixel.
    materials.set(key, new T.MeshStandardMaterial({ map, color: '#3d4346', transparent: true, depthWrite: false }))
  }
  // The game samples model UVs directly, without a glTF texture transform.
  const plane = new T.PlaneGeometry(w, h)
  const uv = plane.attributes.uv
  for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) * (w / 6), uv.getY(i) * (h / 10.5))
  const cover = part(g, plane, materials.get(key), x, y, z)
  cover.castShadow = false
  return cover
}
function server(g, y) {
  const node = group(g, 0, y, 0)
  node.name = 'GPU-4U'
  box(node, ink, 0, 0, -332, 442, 174, 662)
  for (const s of signs) {
    box(node, alloy, s * 231, 0, 0, 20, 175, 5)
    for (const t of signs) {
      stud(node, ink, s * 232, t * 73, 4, 4.5, 5)
      box(node, graphite, s * 219, t * 55, 15, 11, 12, 32)
    }
    block(node, graphite, s * 219, 0, 31, 12, 122, 13)
  }
  for (let col = -1; col <= 1; col++) {
    const x = col * 132
    fan(node, x, 0, 1, 57)
    grille(node, x, 0, 6, 130, 145)
  }
  stud(node, trim, -206, 60, 3, 7, 4)
  stud(node, '+#89cf72', -206, 43, 4, 2.5, 4)
  for (const j of signs) box(node, alloy, 205, j * 11, 2, 8, 16, 4)
}
function network(g, y) {
  const net = group(g, 0, y, 0)
  net.name = 'PatchPanel-Switch'
  for (const s of signs) {
    box(net, s === 1 ? graphite : alloy, 0, 22 * s, -10, 482, 43, 26)
    for (let j = 0; j < 16; j++) {
      const x = (j - 7.5) * 22
      box(net, ink, x, 22 * s, 4, 18, 16, 4)
      box(net, '#525b5d', x, 22 * s - 3, 6, 12, 3, 1)
      if (s < 0 && j > 0 && j <= 6) box(net, '+#9fce61', x - 6, -11, 5, 2.6, 2, 2)
    }
  }
  for (let j = 0; j < 6; j++) {
    const x = (j - 7.5) * 22
    for (const s of signs) box(net, trim, x + (s < 0 ? 22 : 0), 22 * s, 14, 13, 11, 16)
    wire(
      net,
      j < 4 ? '#426d88' : '#b7b9ab',
      3,
      [x, 22, 20],
      [x, 23, 45],
      [x + 9, 0, 54],
      [x + 22, -23, 44],
      [x + 22, -22, 20],
    )
  }
}

// The plinth, roof and corner posts define the block. Recess all hardware.
export function core() {
  const g = group()
  g.name = 'ProtocolCore'
  g.scale.setScalar(0.001)
  const mid = 500
  block(g, graphite, 0, 26, 0, 1000, 52, 1000)
  block(g, graphite, 0, 971, 0, 1000, 46, 1000)
  block(g, graphite, 0, 997, -405, 380, 6, 190)
  block(g, graphite, 0, 997, 285, 380, 6, 430)
  box(g, ink, 0, mid, -470, 962, 898, 24)
  for (const s of signs) {
    block(g, graphite, s * 345, 997, 0, 310, 6, 1000)
    const side = planeAt(g, 500 * s, mid, 0, s * quarter)
    box(side, ink, 0, 0, -16, 956, 896, 18)
    block(side, graphite, 0, 0, -8, 940, 886, 12)
    block(side, ink, 0, 343, -1.5, 90, 30, 2)
    box(side, alloy, 0, 338, -0.5, 68, 8, 1)
    for (const t of signs) {
      block(g, graphite, s * 486, mid, t * 486, 28, 896, 28)
      for (let j = 0; j < 5; j++) box(side, ink, 0, t * (401 - j * 11), -1.5, 666, 5, 1)
      const roof = group(g, s * 97, 994.5, -120 + t * 97)
      roof.rotation.x = -quarter
      box(roof, ink, 0, 0, 0, 180, 180, 0.6)
      fan(roof, 0, 0, 0.1, 78)
      grille(roof, 0, 0, 5.5, 180, 180)
    }
    // Intake columns flank a single 19-inch equipment bay.
    block(g, graphite, 406 * s, mid, 480, 130, 896, 32)
    box(g, ink, 406 * s, mid, 496, 98, 843, 2)
    grille(g, 406 * s, mid, 498, 96, 841)
    box(g, ink, 291 * s, mid, 385, 99, 896, 28)
    box(g, alloy, 237 * s, mid, 393, 22, 892, 10)
    block(g, graphite, 315 * s, mid, 480, 49, 890, 16)
    block(g, graphite, 0, mid + 438 * s, 480, 584, 18, 16)
    pin(g, alloy, -337, mid + 322 * s, 489, 6, 56)
  }
  const bay = group(g, 0, mid - 10 * unit, 400)
  for (let j = 0; j < 4; j++) server(bay, (2 + j * 4) * unit)
  box(bay, ink, 0, 17 * unit, -4, 482, 87, 10)
  grille(bay, 0, 17 * unit, 2, 436, 72)
  network(bay, 19 * unit)

  pane(g, 0, mid, 484, 590, 865)
  block(g, ink, 315, mid, 490, 29, 174, 6)
  block(g, alloy, 315, mid + 17, 494, 14, 114, 8)
  stud(g, trim, 315, mid - 60, 495, 10, 6)
  box(g, ink, 315, mid - 60, 499, 2, 11, 1)
  const rear = planeAt(g, 0, mid, -490, Math.PI)
  grille(rear, 0, 0, 0, 870, 816)
  for (const s of signs) {
    block(rear, graphite, s * 453, 0, 0, 38, 896, 14)
    block(rear, graphite, 0, s * 428, 0, 870, 40, 14)
  }
  stud(rear, trim, 453, 0, 8, 11, 4)
  return g
}
