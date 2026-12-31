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
  brass = '#b6904b',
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
  const key = 'mesh' + w + '/' + h
  if (!materials.has(key)) {
    const map = new T.CanvasTexture(perforations)
    map.wrapS = map.wrapT = T.RepeatWrapping
    map.repeat.set(w / 6, h / 10.5)
    materials.set(key, new T.MeshStandardMaterial({ map, color: '#3d4346', alphaTest: 0.48, side: T.DoubleSide }))
  }
  const cover = part(g, new T.PlaneGeometry(w, h), materials.get(key), x, y, z)
  cover.castShadow = false
  return cover
}
function feet(g, w, d) {
  for (const s of signs)
    for (const t of signs) {
      pin(g, rubber, s * (w / 2 - 34), 9, t * (d / 2 - 34), 21, 18)
      pin(g, alloy, s * (w / 2 - 34), 18, t * (d / 2 - 34), 21, 5)
    }
}
function whip(g, x, angle) {
  const hinge = group(g, x, 12, 0)
  pin(hinge, ink, 0, 0, 0, 6, 22)
  const rod = group(hinge, 0, 10, 0)
  rod.rotation.z = angle
  pin(rod, graphite, 0, 8, 0, 7, 18)
  part(rod, new T.CylinderGeometry(4, 6, 136, 12), rubber, 0, 84, 0)
}
// External coax pair runs from the PCIe bracket to a magnetic roof mount.
function wireless(back, y, h, style) {
  const bracket = group(back, 0, y, 0)
  bracket.name = 'WiFi-PCIe'
  box(bracket, alloy, 0, 0, 0, 115, 19, 3)
  box(bracket, '#22453b', 0, 0, -52, 84, 2, 102)
  box(bracket, trim, 0, 4, -59, 31, 6, 26)
  if (style !== 'direct') {
    block(back, rubber, 0, h + 8, -133, 119, 16, 70)
    if (style === 'fin') block(back, graphite, 0, h + 83, -133, 58, 140, 19).rotation.x = -0.15
    else {
      const mount = group(back, 0, h + 16, -133)
      for (const s of signs) whip(mount, s * 38, -s * (style === 'pair' ? 0.3 : 0.095))
    }
  }
  for (const s of signs) {
    stud(bracket, brass, 18 * s, 0, 7, 5.5, 14)
    if (style === 'direct') {
      stud(bracket, ink, 18 * s, 0, 21, 7, 19)
      const mount = group(bracket, 18 * s, -10, 29)
      whip(mount, 0, -s * 0.31)
    } else {
      stud(bracket, rubber, 18 * s, 0, 23, 6, 22)
      wire(
        back,
        rubber,
        2.35,
        [18 * s, y, 32],
        [24 * s, y + 9, 63],
        [32 * s, h - 19, 34],
        [25 * s, h + 8, 2],
        [18 * s, h + 9, -99],
      )
    }
  }
}
function drive(g, x, y, z) {
  box(g, alloy, x, y, z, 99, 27, 8)
  box(g, ink, x, y, z + 4, 97, 25, 4)
  box(g, graphite, x - 8, y, z + 7, 73, 19, 4)
  for (let j = -1; j <= 1; j++) box(g, ink, x - 9, y + j * 4, z + 9, 55, 2, 1)
  box(g, '#767f82', x + 37, y, z + 8, 12, 18, 3)
  box(g, '+#91ca67', x - 43, y + 7, z + 10, 3, 2, 1)
}
function server(g, y, storage) {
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
    const x = col * 132,
      y = storage ? 42 : 0
    fan(node, x, y, 1, storage ? 36 : 57)
    grille(node, x, y, 6, 130, storage ? 79 : 145)
  }
  if (storage) {
    for (let c = 0; c < 4; c++) for (let r = 0; r < 3; r++) drive(node, (c - 1.5) * 102, -13 - r * 29, 3)
  }
  stud(node, trim, -206, 60, 3, 7, 4)
  stud(node, '+#89cf72', -206, 43, 4, 2.5, 4)
  for (const j of signs) box(node, alloy, 205, j * 11, 2, 8, 16, 4)
  const rear = planeAt(node, 0, 0, -677, Math.PI)
  box(rear, '#555e60', 0, 0, -3, 442, 172, 6)
  for (const s of signs) {
    box(rear, ink, 155 * s, 0, 2, 118, 148, 4)
    grille(rear, 155 * s, 21, 5, 108, 92)
    box(rear, alloy, 155 * s, -49, 5, 105, 35, 4)
    box(rear, ink, 155 * s, -49, 8, 34, 23, 6)
  }
  for (let j = 0; j < 5; j++) box(rear, ink, 0, -59 + j * 22, 2, 114, 14, 3)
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
function rack(g, i) {
  const u = [12, 10, 15][i],
    h = 104 + u * unit,
    mid = (h + 20) / 2,
    frame = [graphite, '#b7bab6', '#464f55'][i]
  feet(g, 600, 760)
  block(g, frame, 0, 42, 0, 600, 44, 760)
  block(g, frame, 0, h - 22, 0, 600, 44, 760)
  box(g, ink, 0, mid, -367, 588, h - 80, 20)
  for (const s of signs) {
    const side = planeAt(g, 300 * s, mid, 0, s * quarter)
    box(side, ink, 0, 0, -12, 730, h - 94, 12)
    block(side, frame, 0, 0, -7, 704, h - 108, 12)
    for (const t of signs)
      for (let j = 0; j < 4; j++) box(side, ink, 0, t * ((h - 122) / 2 - 20 - j * 10), -0.5, 488, 4, 0.8)
    block(side, ink, 0, h / 2 - 137, 1, 78, 28, 4)
    box(side, alloy, 0, h / 2 - 141, 4, 59, 8, 2)
    box(g, frame, s * 282, mid, -368, 34, h - 104, 24)
    box(g, alloy, s * 237, mid, 291, 22, h - 105, 10)
    for (let j = 0; j < u; j++) box(g, ink, s * 237, 86 + j * unit, 297, 8, 8, 2)
    block(g, frame, s * 277, mid, 363, 46, h - 89, 31)
    for (let j = 0; j < 9; j++) box(g, ink, j * 53 - 212, mid + s * (h / 2 - 33), 380, 40, 5, 1)
    const roof = group(g, s * 88, h + 0.4, -110)
    roof.rotation.x = -quarter
    box(roof, ink, 0, 0, 0, 149, 149, 0.6)
    fan(roof, 0, 0, 1, 65)
    grille(roof, 0, 0, 5, 148, 148)
  }
  const bay = group(g, 0, 64, 298),
    qty = i === 2 ? 3 : 2
  for (let j = 0; j < qty; j++) server(bay, (2 + j * 4) * unit, i === 1 || (j === 0 && i === 2))
  if (i === 0)
    for (let j = 0; j < 2; j++) {
      box(bay, graphite, 0, (8.5 + j) * unit, -5, 482, 43, 12)
      grille(bay, 0, (8.5 + j) * unit, 2, 435, 34)
    }
  if (i === 2) box(bay, graphite, 0, 12.5 * unit, -5, 482, 43, 12)
  network(bay, (u - 1) * unit)
  const door = group(g, 0, mid, 379)
  for (const s of signs) {
    block(door, ink, s * 244, 0, 0, 19, h - 83, 12)
    block(door, ink, 0, s * ((h - 83) / 2 - 8), 0, 476, 16, 12)
    pin(door, alloy, -256, s * (h / 2 - 138), 0, 6, 45)
  }
  pane(door, 0, 0, 1, 479, h - 99)
  stud(door, trim, 242, 0, 10, 14, 13)
  stud(door, ink, 242, 0, 17, 9, 2)
  box(door, trim, 242, 0, 18, 2, 11, 1)
  wireless(planeAt(g, 0, 0, -379, Math.PI), 64 + (qty * 4 - 0.5) * unit, h, ['pair', 'upright', 'fin'][i])
}

function workstation(g, i) {
  const wide = i === 5,
    white = i === 4,
    w = wide ? 524 : 568,
    d = wide ? 328 : 268,
    h = wide ? 498 : 575
  const shell = white ? '#c4c7c5' : wide ? '#404549' : graphite
  const back = -w / 2,
    front = w / 2,
    z = d / 2,
    mid = (h + 20) / 2
  feet(g, w, d)
  block(g, shell, 0, 36, 0, w, 32, d)
  block(g, shell, 0, h - 15, 0, w, 30, d)
  block(g, shell, 0, mid, -z + 6, w, h - 66, 12)
  if (wide) grille(planeAt(g, 0, mid, -z, Math.PI), 93 - front, 0, 1, 128, 385)
  const rear = planeAt(g, back, 0, 0, -quarter)
  box(rear, graphite, 0, mid, -6, d - 11, h - 72, 12)
  const slots = group(rear, wide ? 72 : 0, wide ? 224 : 180, 1)
  if (wide) slots.rotation.z = quarter
  for (let j = 0; j < (wide ? 3 : 6); j++) {
    const y = j * 21
    box(slots, alloy, 0, y, 0, 117, 18, 2)
    if (wide ? j === 0 : j % (white ? 2 : 4) === 0) {
      for (let k = 0; k < 4; k++) box(slots, ink, k * 25 - 38, y, 2, 17, 6, 3)
    } else grille(slots, 0, y, 2, 108, 14)
  }
  box(rear, alloy, -65, h - 134, 1, 49, 146, 3)
  for (let j = 0; j < 6; j++) box(rear, ink, -65, h - 84 - j * 20, 4, 29, 12, 4)
  grille(rear, 36, h - 134, 4, 116, 116)
  grille(rear, 14, 99, 4, 117, 72)
  box(rear, ink, -75, 94, 5, 34, 23, 10)
  wireless(rear, 148, h, wide ? 'fin' : white ? 'pair' : 'direct')
  const face = planeAt(g, front, 0, 0, quarter)
  const fans = wide ? group(g, front - 93, 0, -z + 100) : group(face, 0, 0, -35)
  for (let k = -1; k <= 1; k++) {
    const y = mid + k * (wide ? 127 : 146)
    box(fans, ink, 0, y, -14, wide ? 126 : 144, wide ? 126 : 144, 25)
    fan(fans, 0, y, 0, wide ? 58 : 67)
  }
  if (wide) {
    pane(face, 0, mid, 0, d - 24, h - 72)
    block(face, shell, z - 23, mid, 0, 46, h - 68, 10)
  } else {
    for (const s of signs) box(face, ink, s * (z - 16), mid, -5, 24, h - 74, 7)
    grille(face, 0, mid, 0, d - 25, h - 80)
    for (let j = -10; j <= 10; j++) block(face, shell, j * 12, mid, 5, white ? 5 : 3, h - 75, 10)
  }
  const io = group(g, front - 25, h + 1, 0)
  io.rotation.x = -quarter
  for (const x of [-1, 1]) box(io, ink, 0, x * 15, 0, 7, 15, 3)
  stud(io, alloy, 0, 50, 0, 9, 3)
  stud(io, '+#8cbd6a', 0, 68, 1, 2, 2)
  grille(io, -193, 0, 1, 254, 162)
  // Glass side with perimeter frame, motherboard, CPU cooler and DIMMs.
  pane(g, 0, mid, z, w - 20, h - 68)
  for (const s of signs) {
    block(g, shell, s * (front - 9), mid, z - 4, 18, h - 66, 10)
    for (const t of signs) stud(g, alloy, s * (front - 9), mid + t * (h / 2 - 56), z + 2, 4, 3)
  }
  const board = group(g, back + 175, 0, -77)
  box(g, ink, 0, mid, -99, w - 24, h - 74, 12)
  box(board, '#283532', 0, mid, 11, 321, h - 121, 5)
  block(board, graphite, -76, h - 150, 59, 110, 108, 92)
  for (let j = 0; j < 11; j++) box(board, alloy, -119 + j * 8.6, h - 150, 106, 3, 99, 3)
  for (let j = 0; j < 4; j++) block(board, j % 2 ? alloy : ink, 21 + j * 16, h - 159, 30, 8, 135, 33)
  for (let j = 0; j < 3; j++) box(board, graphite, 119, h - 119 - j * 43, 26, 44, 30, 25)
  block(g, shell, wide ? -84 : -19, 93, 0, wide ? w - 204 : w - 74, 81, d - 37)
  for (let j = 0; j < 15; j++) box(g, ink, back + 45 + j * 7, 91, z - 17, 3, 38, 2)
  if (wide) {
    box(g, graphite, -130, 148, 45, 238, 20, 56)
    block(g, ink, -71, 224, 65, 343, 134, 62)
    block(g, alloy, -71, 224, 99, 336, 118, 9)
    for (const s of signs) wire(g, rubber, 4, [39 + s * 5, 283, 60], [47 + s * 5, 311, 44], [63 + s * 5, 297, -93])
    for (let j = -1; j <= 1; j++) fan(g, -71 + j * 108, 224, 105, 50)
  } else {
    for (let j = 0; j < (white ? 3 : 2); j++) {
      const y = 190 + j * (white ? 42 : 84)
      block(g, ink, back + 175, y, 8, 322, 38, 133)
      box(g, alloy, back + 175, y + 17, 10, 323, 4, 142)
      box(g, graphite, back + 175, y - 17, 70, 324, 9, 12)
      for (let k = 0; k < 22; k++) box(g, alloy, back + 81 + k * 6, y + 2, 76, 3, 24, 3)
      box(g, graphite, back + 283, y + 3, 80, 32, 14, 16)
      for (const s of signs)
        wire(
          g,
          rubber,
          4,
          [back + 283, y + 3 * s, 87],
          [back + 297, y + 4 * s, 111],
          [back + 355, y + 5 * s, 92],
          [back + 365, y + 5 * s, -93],
        )
    }
  }
}
export const cabinets = [
  ['Rack12', '双主机柜', '12U · 石墨黑', '两台 4U 主机，前置进风网。双天线磁吸在顶板，馈线从背部接入。'],
  ['Rack10', '存储机柜', '10U · 浅灰', '玻璃门内是硬盘托架和配线架。两根直立天线共用一个磁吸底座。'],
  ['Rack15', '混合机柜', '15U · 深灰', '三台主机共用机柜。顶置一体式天线罩，玻璃门右侧配圆锁。'],
  ['Tower', '双卡工作站', '双卡 · 石墨黑', '两根天线直接装在后挡板上。从侧窗可以看到显卡和供电线。'],
  ['Compute', '三卡工作站', '三卡 · 暖白', '三张双槽卡紧邻排列。无线网卡用两根馈线连接机顶天线。'],
  ['Showcase', '双面玻璃', '竖装 · 钛灰', '三风扇显卡竖装，进风移至侧面。顶板后部装一体式天线罩。'],
]
export function core(i) {
  const root = group()
  root.name = cabinets[i][0]
  root.scale.setScalar(0.001)
  if (i < 3) rack(root, i)
  else workstation(root, i)
  return root
}
