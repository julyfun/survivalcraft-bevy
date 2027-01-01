import * as T from 'three'

import { stage, models, atlas } from './world.js'
import { group } from './cores.js'
const { avatar, weapons } = models
const skin = new T.DataTexture(
  Uint8Array.from(atob(avatar.pixels), (c) => c.charCodeAt(0)),
  avatar.size,
  avatar.size,
)
skin.colorSpace = T.SRGBColorSpace
skin.needsUpdate = true
const fabric = new T.MeshLambertMaterial({ map: skin, side: T.DoubleSide })
const equip = new T.MeshLambertMaterial({ map: atlas, side: T.DoubleSide, vertexColors: true })
const V = (...a) => new T.Vector3(...a),
  mix = (a, b, f) => a.clone().lerp(b, f),
  unit = (a, b) => a.clone().sub(b).normalize()
const s = (t, a, b) => T.MathUtils.smoothstep(t, a, b)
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
export function duration(state) {
  return state.running ? 2 / 3 : 1 / 3
}

// Plant the foot on the ground, then bring the heel back under the hip.
function leg(person, side, phase, rise) {
  const name = side > 0 ? 'leg1' : 'leg0',
    m = person[name],
    pos = m.geometry.attributes.position,
    t = (phase + (side > 0 ? 0.5 : 0)) % 1,
    flight = Math.max(0, (t - 0.34) / 0.66),
    hip = V(0, 0.728 + rise, 0),
    foot = V(
      0,
      0.08 + 0.22 * Math.sin(Math.PI * flight) ** 2,
      t < 0.34 ? 1.64 * (t - 0.17) : 0.279 * Math.cos(Math.PI * flight),
    ),
    axis = unit(foot, hip),
    knee = mix(hip, foot, 0.54).addScaledVector(
      V(0, -axis.z, axis.y),
      Math.sqrt(Math.max(0, 0.33 ** 2 - hip.distanceToSquared(foot) / 4)),
    ),
    transform = (a, b, y, z) => {
      const d = b
        .clone()
        .sub(a)
        .divideScalar(b === foot ? 0.298 : 0.35)
      return knee
        .clone()
        .addScaledVector(d, 0.378 - y)
        .addScaledVector(V(0, d.z, -d.y).normalize(), -z)
    }
  avatar.mesh[name][0].forEach(([x, y, z], k) => {
    const p = mix(transform(knee, foot, y, z), transform(hip, knee, y, z), s(y, 0.32, 0.42))
    pos.setXYZ(k, x, p.y, p.z)
  })
  pos.needsUpdate = true
  m.geometry.computeVertexNormals()
}

export function motion(first, state, i) {
  const { scene, cam, light } = stage('motion'),
    running = state.running,
    kind = running ? 0 : state.weapon,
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
    if (name.startsWith('leg')) m.position.x = (name === 'leg0' ? -1 : 1) * (running ? 0.012 : 0.058)
  }
  const weapon = group(scene),
    model = mesh(weapons[[212, 200, 191][kind]], equip)
  weapon.add(model)
  model.scale.setScalar(gun ? 0.36 : 0.39)
  if (bow) model.position.y = -0.156
  const view = { turn: 0, tilt: 0, zoom: 1 }
  const length = duration(state)
  function run(t) {
    light(state.night)
    const p = Math.min(1, t / length),
      phase = p * Math.PI * 2,
      wave = Math.sin(phase),
      rise = running ? -0.038 + 0.04 * Math.cos(2 * phase + 1.05) : 0,
      sway = running ? [0.036, 0.052, 0.015][i] * wave : 0
    if (running) {
      const [x, y, z, pitch, yaw, roll] = [
        [0.135, 1.105, -0.371, -0.32, 0.79, -0.12],
        [0.108, 1.09, -0.315, 0.94, 0.65, -0.34],
        [0.168, 1.175, -0.465, 0.01, 0.23, 0.025],
      ][i]
      weapon.position.set(x + sway, y + rise, z + 0.4 * sway)
      weapon.rotation.set(pitch + 0.55 * sway, yaw + 1.4 * sway, roll - sway, 'YXZ')
    } else {
      const turn = s(p, 0, 0.3) * (1 - s(p, 0.5, 1))
      const pull = s(p, 0, 0.4) - 1.2 * s(p, 0.4, 0.7) + 0.2 * s(p, 0.7, 1)
      const [x, y, z, pitch, yaw, roll] = [
        [-0.08, 0.035, 0.095, -0.12, 0.32, -0.45],
        [-0.045, 0.055, 0.08, 0.16, 0.18, 0.26],
        [-0.02, -0.012, 0.115, -0.045, 0.08, -0.1],
      ][i]
      weapon.position.copy(bow ? V(-0.17, 1.19, -0.456) : V(0.191, 1.178, -0.435))
      weapon.position.add(V(x * turn, y * turn, z * pull))
      weapon.rotation.set((bow ? 0 : 0.07) + pitch * pull, (bow ? -0.18 : 0.24) + yaw * turn, roll * turn, 'YXZ')
    }
    weapon.updateMatrixWorld()
    const world = (point) => point.clone().applyMatrix4(weapon.matrixWorld)
    const right = bow ? V(0.18, 1.02, -0.21) : world(V(0, -0.048, cross ? 0.149 : 0.16))
    const left = bow ? world(V(0, 0, 0)) : world(V(-0.025, -0.055, -0.055))

    person.body.position.y = 0.75 + rise
    person.body.rotation.set(running ? -[0.22, 0.29, 0.15][i] : 0, sway * 2, 0)
    person.body.updateMatrixWorld()
    person.head.position.copy(person.body.localToWorld(V(0, 0.62, 0)))

    if (first) {
      cam.position.set(0, 1.505 + 0.6 * rise, 0.197)
      cam.lookAt(view.turn, 1.122 + view.tilt + 0.6 * rise, -0.94)
      cam.fov = 68 * view.zoom
    } else {
      const az = (running ? 1.15 : 0.98) + view.turn,
        h = 0.222 + view.tilt,
        r = 2.74 * view.zoom
      cam.position.set(Math.sin(az) * r * Math.cos(h), 0.88 + Math.sin(h) * r, -0.18 - Math.cos(az) * r * Math.cos(h))
      cam.lookAt(0, 0.91, -0.18)
      cam.fov = 45
    }
    for (const side of [-1, 1]) {
      if (running) leg(person, side, p, rise)
      // Keep the first-person sleeve roots behind the camera while the hands follow the grips.
      const shoulder = first
        ? cam.localToWorld(V(side * 0.39, -0.32, 0.13))
        : person.body.localToWorld(V(side * 0.236, 0.481, 0))
      arm(person[side === 1 ? 'arm1' : 'arm0'], side, side === 1 ? right : left, shoulder)
    }
  }
  return { scene, cam, view, run }
}
