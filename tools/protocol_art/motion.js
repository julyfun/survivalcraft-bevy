import * as T from 'three'

import { stage } from './world.js'
import { group, box, accents } from './cores.js'
const { avatar, weapons, atlas } = JSON.parse(document.getElementById('models').textContent)
const skin = new T.DataTexture(
  Uint8Array.from(atob(avatar.pixels), (c) => c.charCodeAt(0)),
  avatar.size,
  avatar.size,
)
skin.colorSpace = T.SRGBColorSpace
skin.needsUpdate = true
const fabric = new T.MeshLambertMaterial({ map: skin, side: T.DoubleSide })
const map = new T.TextureLoader().load('data:image/png;base64,' + atlas)
map.flipY = false
map.wrapS = map.wrapT = T.RepeatWrapping
map.colorSpace = T.SRGBColorSpace
map.magFilter = T.NearestFilter
map.minFilter = T.NearestFilter
const equip = new T.MeshLambertMaterial({ map, side: T.DoubleSide, vertexColors: true })
const V = (...a) => new T.Vector3(...a),
  mix = (a, b, f) => a.clone().lerp(b, f),
  unit = (a, b) => a.clone().sub(b).normalize()
const s = (t, a, b) => T.MathUtils.smoothstep(t, a, b),
  pulse = (t, a, b, c, d) => s(t, a, b) * (1 - s(t, c, d))
function mesh([vs, ix], material) {
  const g = new T.BufferGeometry()
  const attr = (n, h, fn) => g.setAttribute(n, new T.Float32BufferAttribute(vs.flatMap(fn), h))
  attr('position', 3, ([x, y, z]) => [x, y, material === fabric ? -z : z])
  attr('uv', 2, (p) => p.slice(3, 5))
  if (material === equip) attr('color', 3, (p) => p.slice(5, 8).map((c) => Math.sqrt(c / 255)))
  g.setIndex(ix)
  g.computeVertexNormals()
  const m = new T.Mesh(g, material)
  m.castShadow = m.receiveShadow = true
  m.frustumCulled = false
  return m
}
function arm(m, side, to, shoulder) {
  const forward = unit(to, shoulder),
    pole = V(side * 0.65, -1, 0.37)
  pole.addScaledVector(forward, -pole.dot(forward)).normalize()
  const d = shoulder.distanceTo(to),
    elbow = mix(shoulder, to, 0.52).addScaledVector(pole, Math.sqrt(Math.max(0.0001, 0.275 ** 2 - (d / 2) ** 2)))
  const up = unit(shoulder, elbow),
    low = unit(elbow, to)
  const across = V().crossVectors(forward, pole).normalize()
  across.negate()
  const frame = (axis) => {
    const z = V().crossVectors(across, axis).normalize(),
      x = V().crossVectors(axis, z)
    return (u, h, w) =>
      elbow
        .clone()
        .addScaledVector(x, u - side * 0.237)
        .addScaledVector(axis, h)
        .addScaledVector(z, -w)
  }
  const upper = frame(up),
    lower = frame(low),
    pos = m.geometry.attributes.position
  avatar.mesh[side === 1 ? 'arm1' : 'arm0'][0].forEach(([x, y, z], k) => {
    const h = y - 0.966
    const p = mix(
      lower(x, (h * elbow.distanceTo(to)) / 0.22, z),
      upper(x, (h * elbow.distanceTo(shoulder)) / 0.273, z),
      s(h, -0.06, 0.06),
    )
    pos.setXYZ(k, p.x, p.y, p.z)
  })
  pos.needsUpdate = true
  m.geometry.computeVertexNormals()
}
export const steps = [
  [
    ['倒火药', 0.4],
    ['压棉塞', 0.4],
    ['放弹丸', 0.6],
  ],
  [
    ['拉弦', 0.75],
    ['装弩箭', 0.35],
  ],
  [['搭箭', 0.35]],
]
export function duration(state) {
  return steps[state.weapon].reduce((r, [_, d]) => r + d, 0)
}
export function motion(first, state) {
  const { scene, cam, light } = stage('motion'),
    i = state.move,
    kind = state.weapon,
    gun = kind === 0,
    cross = kind === 1,
    bow = kind === 2
  const person = {}
  for (const [name, data] of Object.entries(avatar.mesh)) {
    const m = mesh(data, fabric)
    person[name] = m
    scene.add(m)
    if (first && !name.startsWith('arm')) m.visible = false
    if (name === 'head' || name === 'body') {
      const h = name === 'head' ? 1.37 : 0.75
      m.geometry.translate(0, -h, 0)
      m.position.y = h
    }
    if (name.startsWith('leg')) m.position.x = name === 'leg0' ? -0.058 : 0.058
  }
  const weapon = group(scene),
    model = mesh(weapons[[212, 200, 191][kind]], equip)
  weapon.add(model)
  model.scale.setScalar(gun ? 0.36 : 0.39)
  if (bow) model.position.y = -0.156
  if (cross) {
    model.geometry.morphAttributes.position = [
      new T.Float32BufferAttribute(
        weapons[245960][0].flatMap((p) => p.slice(0, 3)),
        3,
      ),
    ]
    model.updateMorphTargets()
  }
  const arrow = gun ? null : mesh(weapons[cross ? 82112 : 192], equip)
  if (arrow) {
    weapon.add(arrow)
    arrow.scale.setScalar(0.39)
    arrow.rotation.x = -Math.PI * 0.5
  }
  const ammo = group(weapon)
  const vial = group(ammo)
  box(vial, '#533d2d', 0, 0.045, 0, 0.062, 0.094, 0.056)
  for (const y of [0.018, 0.073]) box(vial, '#e9b844', 0, y, 0, 0.068, 0.012, 0.06)
  box(vial, '#272b34', 0, -0.011, 0, 0.032, 0.024, 0.028)
  const cotton = box(ammo, '#ffffde', 0, 0.012, 0, 0.049, 0.044, 0.048)
  const ball = new T.Mesh(
    new T.IcosahedronGeometry(0.03, 1),
    new T.MeshStandardMaterial({ color: 0x8f969f, roughness: 0.27, metalness: 0.32 }),
  )
  ammo.add(ball)
  const grains = Array.from({ length: 9 }, () => box(weapon, '#372e21', 0, 0, 0, 0.009, 0.01, 0.01))
  const effects = group(weapon),
    energy = '+' + accents[state.field]
  const ring = new T.Mesh(new T.TorusGeometry(0.114, 0.004, 4, 18), new T.MeshBasicMaterial({ color: accents[state.field] }))
  effects.add(ring)
  const motes = Array.from({ length: 16 }, () => box(effects, energy, 0, 0, 0, 0.016, 0.016, 0.016))
  const glow = new T.PointLight(accents[state.field], 0.24, 1.1)
  effects.add(glow)
  const view = { turn: 0, tilt: 0, zoom: 1 }
  function run(t) {
    light(state.night)
    const p = Math.min(1, t / duration(state)),
      a = pulse(p, 0, 0.22, 0.78, 1)
    const seg = t < 0.4 ? 0 : t < 0.8 ? 1 : 2,
      u = (t - [0, 0.4, 0.8][seg]) / [0.4, 0.4, 0.6][seg]
    const hit = gun ? pulse(u, 0.14, 0.64, 0.71, 0.98) : pulse(p, 0.38, 0.72, 0.76, 0.95)
    const slide = s(p, 0.07, 0.68)
    const [x, y, z, pitch, yaw, roll] = gun
      ? [
          [0.155, 0.977, -0.245, 0.84, 1.095, 0.06],
          [0.217, 1.06, -0.302, 0.266, 1.425, -0.48],
          [0.21, 1.077, -0.362, 0.33, 0.74, -0.25],
        ][i]
      : cross
        ? [
            [0.1, 1.137, -0.374, 0.28, 0.69, -0.08],
            [0.12, 1.11, -0.392, 0.04, 0.77, -0.48],
            [0.147, 1.15, -0.42, 0.14, 0.28, 0.04],
          ][i]
        : [
            [-0.11, 1.12, -0.43, 0.03, -0.1, 0.03],
            [-0.113, 1.15, -0.43, 0, -0.14, -0.94],
            [-0.108, 1.14, -0.42, 0, -0.11, -0.23],
          ][i]
    const idle = bow ? V(-0.17, 1.19, -0.456) : V(0.191, 1.178, -0.435)
    weapon.position.copy(mix(idle, V(x, y, z), a))
    weapon.position.y -= 0.022 * hit * a
    weapon.rotation.set(
      (bow ? 0 : 0.07) * (1 - a) + pitch * a - 0.04 * hit * a,
      (bow ? -0.18 : 0.24) * (1 - a) + yaw * a,
      roll * a,
      'YXZ',
    )
    weapon.updateMatrixWorld()
    const world = (point) => point.clone().applyMatrix4(weapon.matrixWorld)
    const right = bow ? V(0.18, 1.02, -0.21) : world(V(0, -0.048, cross ? 0.149 : 0.16))
    const left = bow ? world(V(0, 0, 0)) : world(V(-0.025, -0.055, -0.055))
    let target = V(),
      support
    ammo.visible = gun && p > 0.096 && p < 0.93
    vial.visible = seg === 0
    cotton.visible = seg === 1
    ball.visible = seg === 2
    if (gun) {
      target = V(0, 0.074, -0.515)
      const off = 1 - hit,
        pour = seg === 0
      ammo.position.copy(target).add(V(-0.042 * off, 0.005 + 0.06 * off + (pour ? 0.055 : 0), -0.015 - 0.105 * off))
      vial.rotation.z = 0.74 * off - 0.22
      grains.forEach((g, k) => {
        g.visible = pour && u > 0.43 && u < 0.92
        g.position.copy(mix(ammo.position, target, (k / 9 + t * 7) % 1)).x += Math.sin(k) * 0.012
      })
      if (!pour) ammo.scale.setScalar(1 - s(u, 0.58, 0.76))
      else ammo.scale.setScalar(1)
      support = world(ammo.position).add(V(-0.075, pour ? 0.063 : 0.029, -0.02))
      if (i !== 2) left.lerp(support, pulse(p, 0.025, 0.149, 0.812, 0.974))
    } else {
      if (cross) model.morphTargetInfluences[0] = slide
      const drop = cross ? s(p, 0.68, 0.94) : s(p, 0.09, 0.85)
      arrow.visible = bow || p > 0.675
      const end = cross ? V(0, 0.072, -0.032) : V(0.044, 0.045, -0.253)
      arrow.position.copy(mix(end.clone().add(cross ? V(-0.14, 0.16, 0) : V(0.28, -0.098, 0.126)), end, drop))
      arrow.rotation.z = (1 - drop) * (cross ? 0.25 : -0.42)
      target = arrow.position.clone()
      if (cross) {
        const pull = V(-0.072, 0.121, -0.16 + 0.31 * slide)
        support = mix(pull, arrow.position.clone().add(V(-0.06, 0.072, 0.091)), s(p, 0.6, 0.73))
        if (i !== 2) left.lerp(world(support), pulse(p, 0.01, 0.15, 0.86, 0.99))
      } else if (i !== 2) right.lerp(world(arrow.position.clone().add(V(0.065, 0, 0.236))), pulse(p, 0, 0.18, 0.78, 1))
    }
    effects.visible = i === 2 && p > 0.01 && p < 0.99
    effects.position.copy(target)
    ring.rotation.y = t * 4
    ring.scale.setScalar(0.64 + 0.44 * (1 - hit))
    glow.intensity = 0.28 * a
    motes.forEach((m, k) => {
      const f = (p * 2.5 + k / 16) % 1,
        ang = (6.283 * k) / 6 + f * 3
      m.position.set(Math.cos(ang) * 0.19 * f, Math.sin(ang) * 0.19 * f, 0.44 * f)
      m.scale.setScalar(0.014 * (1 - f) * a)
    })
    person.head.rotation.set(-a * 0.24, a * 0.14, 0)
    person.body.rotation.x = -0.079 * a
    for (const side of [-1, 1]) {
      const endpoint = side === 1 ? right : left,
        sh = V(side * 0.236, 1.231, -0.04 * a)
      arm(person[side === 1 ? 'arm1' : 'arm0'], side, endpoint, sh)
    }
    if (first) {
      cam.position.set(0, 1.505, 0.197)
      cam.lookAt(0, 1.122 + view.tilt, -0.94)
      cam.fov = 68 * view.zoom
    } else {
      const az = 0.693 + view.turn,
        h = 0.222 + view.tilt,
        r = 2.48 * view.zoom
      cam.position.set(Math.sin(az) * r * Math.cos(h), 0.95 + Math.sin(h) * r, -0.18 - Math.cos(az) * r * Math.cos(h))
      cam.lookAt(0, 0.961, -0.18)
      cam.fov = 45
    }
  }
  return { scene, cam, view, run }
}
