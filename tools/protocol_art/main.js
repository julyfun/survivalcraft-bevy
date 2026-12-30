import * as T from 'three'
import { GLTFExporter } from 'three/addons/exporters/GLTFExporter.js'
import { core } from './cores.js'
import { display, stops, boundaryColors } from './world.js'
import { icons, protocols, svg, leds, defaultLeds } from './icons.js'
import { motion, duration, steps } from './motion.js'
const $ = (id) => document.getElementById(id)
const state = {
  tab: 1,
  core: 1,
  enabled: new Set(['noDig', 'reload']),
  colors: { ...defaultLeds },
  mix: 3,
  copies: 1,
  opacity: 60,
  viewpoint: 0,
  icon: 0,
  move: 0,
  weapon: 0,
  distance: 3.35,
  pattern: 1,
  night: false,
  explode: false,
  paused: false,
  speed: 1,
}
const titles = ['机匣', '棱镜', '星门'],
  patterns = ['扫描幕', '方格墙'],
  views = ['远景', '接近', '近景', '区内'],
  moves = ['抬手装填', '横置装填', '牵引装填'],
  labels = ['三发回转', '斜置双弹', '单发回转']
const notes = [
  '镶铜护角包住散热栅，顶部亮起表示工作中。',
  '白色支架保护悬浮内芯，中心留空，四面可见。',
  '四角锚定底座，双柱托起菱形场环。可分三层拼装。',
]
const hints = [
  '彩色边棱勾勒体积，远处仍有一层薄薄的透光面。',
  '接触线沿台阶和梁柱转折，门洞保持畅通。',
  '靠近的部分浮现协议纹样，远侧墙面保持通透。',
]
const motionNotes = [
  '手跟随装填点，动作幅度大，能看清材料依次入位。',
  '武器向侧面倾转，尽量空出准星。短距离交火时更容易跟踪目标。',
  '弹药沿光环吸入，双手留在武器上。特效最强，也更容易遮住目标。',
]
const abc = 'ABC',
  choices = [0, 1, 2]
const btn = (key, value, label, cls = '') =>
  `<button class="${state[key] === value ? 'on ' : ''}${cls}" data-key="${key}" data-value="${value}">${label}</button>`
const seg = (k, options, pre = '') =>
  `<div class="choice">${pre ? '<small>' + pre + '</small>' : ''}<div class="segments">${options.map((opt, j) => btn(k, j, opt)).join('')}</div></div>`
const grid = (f) =>
  '<div class="grid">' +
  choices.map((i) => `<article class="tile" style="--tone:var(--${'abc'[i]})">${f(i)}</article>`).join('') +
  '</div>'
const title = (s, n = '', end = '') => `<div class="bar"><h2>${s}</h2><span class="desc">${n}</span>${end}</div>`
const frame = (type, i, caption, extra = '') =>
  `<div class="frame ${type}"><canvas data-type="${type}" data-i="${i}"></canvas>${caption && `<div class="pill">${caption}</div>`}${extra}</div>`
const line = (h, m) => `<div class="line"><h3>${h}</h3><span class="meta">${m}</span></div>`
const hud = (i, text = '上膛 [R]', sub = '霰弹 ×12', w = 0) =>
  `<div class="hud"><div>${text}<br><em>${sub}</em></div><div class="btn">${icons[i]}<i style="width:${w}%"></i></div></div>`
const save = (k, i) => `<button data-save="${k}" data-index="${i}">↓ ${k}</button>`
const crosshair = '<div class="aim">+</div>'
const pairs = (arr) => arr.map((v, i) => abc[i] + '　' + v)
function overview() {
  return (
    title(
      '核心模型',
      '拖动旋转，滚轮缩放。三款分别按自身尺寸构图。',
      '<div class="choice">' + btn('explode', !state.explode, state.explode ? '合上外壳' : '拆件预览') + '</div>',
    ) +
    grid(
      (i) =>
        frame('core', i, abc[i] + '　' + titles[i]) +
        line(['铜壳机匣', '悬浮棱镜', '双柱星门'][i], i === 2 ? '3 × 3 格 · 拼装' : '1 格 · 整体') +
        `<p>${notes[i]}</p>`,
    ) +
    title('边界效果', '同一空间，三个观察距离。', seg('pattern', patterns)) +
    grid((i) => frame('field', i, views[i] + '　' + stops[i] + ' m') + '<div class="line"><p>' + hints[i] + '</p></div>')
  )
}
const ledNames = ['白', '青', '红', '蓝', '黄', '绿', '橙', '品红']
function lab(active, colors) {
  const { core: c, icon: i, enabled } = state
  const chips = protocols(i)
    .map(({ id, name, path }) => {
      const led = state.colors[id]
      const choices = leds
        .map((color, j) => `<option value="${j}" ${led === j ? 'selected' : ''}>${ledNames[j]}　${color}</option>`)
        .join('')
      return `<div class="protocol" style="--tone:${leds[led]}"><button data-key="protocol" data-value="${id}" aria-pressed="${enabled.has(id)}">${svg(path)}${name}</button><label title="${name} · ${ledNames[led]} ${leds[led]}"><select data-led="${id}" aria-label="${name} LED 颜色">${choices}</select></label></div>`
    })
    .join('')
  const status = active.map((p) => `<span title="${p.name}">${svg(p.path)}</span>`).join('')
  const counts = [1, 8, 30].map((n) => btn('copies', n, n * active.length + ' 条')).join('')
  const mixes = colors
    .map((color, j) =>
      btn(
        'mix',
        j,
        `<i style="background:${color}"></i>${['RGB 平均', '线性光', '等比提亮', '限亮混色'][j]} <code>${color}</code>`,
      ),
    )
    .join('')
  return (
    title('边界混色', '点击协议开关，点击色块换色。', seg('pattern', patterns)) +
    `<div class="rules"><div class="switches">${chips}</div>` +
    (active.length ? `<div class="choice"><small>模拟数量</small><div class="segments">${counts}</div></div>` : '') +
    '<button id="restore">恢复配色</button></div>' +
    frame(
      'scene',
      c,
      '',
      crosshair + (status ? `<div class="applied">${status}</div>` : '') + (enabled.has('reload') ? hud(i) : ''),
    ) +
    `<div class="mixes">${mixes || '所有协议已关闭，边界隐藏。'}</div>` +
    '<div class="row"><div class="segments">' +
    stops.map((v, j) => btn('distance', v, views[j])).join('') +
    '</div><input id="walk" type="range" min="-42" max="3" step=".05" aria-label="走近边界"><div class="time" id="gap"></div></div>' +
    '<div class="wide">' +
    `<label class="choice"><small>彩光不透明度</small><input id="opacity" type="range" value="${state.opacity}" min="0" max="100" step="5"><output class="time">${state.opacity}%</output></label>` +
    seg('viewpoint', ['地面', '顶角'], '机位') +
    seg('core', pairs(titles), '核心') +
    seg('icon', pairs(labels), '图标') +
    '</div>'
  )
}
function walk(d) {
  state.distance = d
  $('walk').value = -d
  $('gap').textContent = (d < 0 ? '区内 ' : '区外 ') + Math.abs(d).toFixed(2) + ' m'
  document.querySelector('.scene').classList.toggle('inside', d < 0)
  document.querySelectorAll('[data-key=distance]').forEach((b) => b.classList.toggle('on', Number(b.dataset.value) === d))
}
function movement() {
  return (
    title('上膛动作', '', seg('weapon', ['火枪', '弩', '弓']) + seg('move', pairs(moves))) +
    '<div class="grid split">' +
    frame('motion', 0, '第一视角', crosshair + hud(state.icon)) +
    frame('motion', 1, '第三视角') +
    '</div>' +
    '<div class="row"><button id="restart">重播</button><input id="seek" aria-label="动作时间" type="range" min="0" max="1000"><div class="time" id="clock"></div>' +
    '<div class="segments">' +
    [0.25, 0.5, 1].map((v) => btn('speed', v, v + ' ×')).join('') +
    '</div>' +
    '</div>' +
    '<div class="score">' +
    steps[state.weapon]
      .map(([n, d]) => `<div class="step" style="flex:${100 * d}">${n}<span>${d.toFixed(2)} s</span></div>`)
      .join('') +
    '</div>' +
    '<p class="note"><b>' +
    abc[state.move] +
    '　' +
    moves[state.move] +
    '</b>' +
    motionNotes[state.move] +
    '</p>'
  )
}
function symbols() {
  return (
    title('上膛图标', '大图与 40、24 像素的轮廓对比。选择后可在其余页面预览。') +
    grid(
      (i) =>
        `<div class="frame icons"><b>${abc[i]}</b>${icons[i].repeat(3)}</div><div class="line"><h3>${labels[i]}</h3>${btn('icon', i, state.icon === i ? '已选择' : '选用')}${save('SVG', i)}</div><p>${['三发弹药配短弧箭头，强调换弹动作。', '轮廓最简单，也容易被看成弹药库存。', '单发弹药配回转箭头，小尺寸下箭头更突出。'][i]}</p>`,
    ) +
    title('右侧动态按钮', '沿用半透明底板、内侧圆角与白色图形。') +
    grid((i) =>
      frame(
        'mocks',
        i,
        ['可装填', '进行中', '缺料'][i],
        hud(
          state.icon,
          ['上膛 [R]', '压棉塞', '缺少棉团'][i],
          ['霰弹 ×12', '0.62 / 1.40 s', '上膛 [R]'][i],
          i === 1 ? 44 : 0,
        ),
      ),
    ) +
    '<p class="note">装填时只在底部推进细条。缺料时保留位置和按键，避免误触骑乘。</p>'
  )
}
const renderer = new T.WebGLRenderer({ antialias: true, alpha: false, preserveDrawingBuffer: true })
renderer.shadowMap.enabled = true
renderer.shadowMap.type = T.PCFSoftShadowMap
let panels = [],
  time = 0,
  last = 0
function status() {
  $('pause').textContent = state.paused ? '继续播放' : '暂停动画'
  $('light').textContent = state.night ? '切到日景' : '切到夜景'
}
function renderPage() {
  $('fail').textContent = ''
  $('nav').innerHTML = ['方案对照', '边界漫游', '上膛动作', '图标与 HUD'].map((n, i) => btn('tab', i, n)).join('')
  const active = protocols(state.icon).filter((p) => state.enabled.has(p.id))
  const colors = boundaryColors(active.map((p) => leds[state.colors[p.id]]))
  $('app').innerHTML = [overview, lab, movement, symbols][state.tab](active, colors)
  $('help').textContent = [
    'GLB 导出装配后的静态模型。',
    '模拟数量按当前配色比例增加协议，只增强边缘辉光。每种图标在一组中显示一次。',
    '空格播放或暂停，R 重播。拖动第三视角调整机位。',
    'SVG 为透明底单色矢量图。',
  ][state.tab]
  if (state.tab === 0) $('help').innerHTML += choices.map((i) => `　${abc[i]} ` + save('GLB', i)).join('')
  if ($('walk')) {
    $('opacity').oninput = (e) => {
      state.opacity = e.target.valueAsNumber
      e.target.nextElementSibling.value = state.opacity + '%'
      draw()
    }
    $('restore').onclick = () => {
      state.colors = { ...defaultLeds }
      renderPage()
    }
    for (const el of document.querySelectorAll('[data-led]'))
      el.onchange = () => {
        state.colors[el.dataset.led] = Number(el.value)
        renderPage()
      }
    walk(state.distance)
    $('walk').oninput = (e) => {
      walk(-Number(e.target.value))
      draw()
    }
  }
  const input = $('seek')
  if (input) {
    input.oninput = () => {
      state.paused = true
      time = (duration(state) * input.value) / 1000
      status()
      draw()
    }
    $('restart').onclick = restart
  }
  status()
  for (const { scene } of panels)
    scene.traverse((m) => {
      if (m.isDirectionalLight) m.shadow.dispose()
      if (m.geometry && m.geometry.type !== 'BoxGeometry') m.geometry.dispose()
      if (m.isInstancedMesh) {
        m.geometry.dispose()
        m.material.dispose()
        m.dispose()
      }
      if (m.material?.isShaderMaterial || m.material?.isMeshBasicMaterial) m.material.dispose()
    })
  const prior = panels[0]
  panels = Array.from(document.querySelectorAll('canvas'), (canvas) => {
    const { type, i } = canvas.dataset
    const panel = type === 'motion' ? motion(i === '0', state) : display(+i, type, state, active, colors[state.mix])
    const view = panel.view
    if (type === 'scene' && prior?.canvas.dataset.type === 'scene') Object.assign(view, prior.view)
    canvas.onpointerdown = (e) => canvas.setPointerCapture(e.pointerId)
    canvas.onpointermove = (e) => {
      if (!canvas.hasPointerCapture(e.pointerId)) return
      view.turn += e.movementX * 0.012
      view.tilt = T.MathUtils.clamp(view.tilt + e.movementY * 0.008, -0.31, 0.82)
      draw()
    }
    canvas.onwheel = (e) => {
      if (type === 'mocks' || type === 'field') return
      e.preventDefault()
      view.zoom = T.MathUtils.clamp(view.zoom + e.deltaY * 0.001, 0.63, 1.42)
      draw()
    }
    return { ...panel, canvas, ctx: canvas.getContext('2d') }
  })
  draw()
}
function draw() {
  let t = time
  if (state.tab === 2) {
    const dur = duration(state)
    t = Math.min(time % (dur + 0.55), dur)
    $('seek').value = (t * 1000) / dur
    $('clock').textContent = t.toFixed(2) + ' / ' + dur.toFixed(2) + ' s'
    let start = 0
    document.querySelectorAll('.step').forEach((el, k) => {
      const [name, len] = steps[state.weapon][k]
      const active = t >= start && t < start + len && t < dur
      el.classList.toggle('active', active)
      if (active) document.querySelector('.hud>div').innerHTML = name + '<br><em>上膛 [R]</em>'
      start += len
    })
    if (t >= dur) document.querySelector('.hud>div').textContent = '就绪'
    document.querySelector('.btn i').style.width = (100 * t) / dur + '%'
  }
  for (const { canvas, ctx, run, scene, cam } of panels) {
    const ratio = Math.min(1.65, window.devicePixelRatio),
      w = Math.round(canvas.clientWidth * ratio),
      h = Math.round(canvas.clientHeight * ratio)
    if (!w || !h) continue
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w
      canvas.height = h
    }
    if (renderer.domElement.width !== w || renderer.domElement.height !== h) renderer.setSize(w, h, false)
    cam.aspect = w / h
    run(t)
    cam.updateProjectionMatrix()
    renderer.render(scene, cam)
    ctx.drawImage(renderer.domElement, 0, 0)
  }
}
function restart() {
  state.paused = false
  time = 0
  last = performance.now()
  status()
  draw()
}
function pause() {
  state.paused = !state.paused
  status()
}
async function download(k, i) {
  const data = k === 'SVG' ? icons[i] : await new GLTFExporter().parseAsync(core(i).root, { binary: true })
  const a = document.createElement('a')
  a.href = URL.createObjectURL(new Blob([data], { type: k === 'SVG' ? 'image/svg+xml' : 'model/gltf-binary' }))
  a.download = (k === 'SVG' ? 'reload-' : 'core-') + abc[i] + '.' + k.toLowerCase()
  a.click()
  setTimeout(() => URL.revokeObjectURL(a.href), 5000)
}
document.onclick = (e) => {
  const b = e.target.closest('button')
  if (!b) return
  const { key, value, save, index } = b.dataset
  if (save) download(save, +index)
  if (key === 'protocol') {
    if (state.enabled.has(value)) state.enabled.delete(value)
    else state.enabled.add(value)
    renderPage()
    return
  }
  if (key === 'distance') {
    walk(Number(value))
    draw()
    return
  }
  if (key === 'pattern') {
    state.pattern = Number(value)
    document.querySelectorAll('[data-key=pattern]').forEach((el) => el.classList.toggle('on', el === b))
    draw()
    return
  }
  if (key) {
    state[key] = JSON.parse(value)
    if (key === 'tab') time = 0
    else if (key === 'weapon' || key === 'move') time = state.paused ? duration(state) * 0.47 : 0
    renderPage()
  }
}
$('light').onclick = () => {
  state.night = !state.night
  status()
  draw()
}
$('pause').onclick = pause
window.onkeydown = (e) => {
  if (e.repeat) return
  if (e.code === 'Space') {
    e.preventDefault()
    pause()
  }
  if (e.code === 'KeyR') restart()
}
window.onresize = draw
window.addEventListener('load', draw)

function loop(now) {
  if (!state.paused) {
    time += Math.min(0.25, (now - last) / 1000) * (state.tab === 2 ? state.speed : 1)
    draw()
  }
  last = now
  requestAnimationFrame(loop)
}
renderPage()
requestAnimationFrame(loop)
