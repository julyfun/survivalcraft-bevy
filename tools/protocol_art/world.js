import * as T from 'three'
import { box, accents, core } from './cores.js'
const rand = T.MathUtils.seededRandom
export const models = JSON.parse(document.getElementById('models').textContent)
const texture = (data) => new T.TextureLoader().load('data:image/png;base64,' + data)
export const atlas = texture(models.atlas)
atlas.flipY = false
atlas.wrapS = atlas.wrapT = T.RepeatWrapping
atlas.colorSpace = T.SRGBColorSpace
atlas.magFilter = T.NearestFilter
atlas.minFilter = T.NearestMipmapLinearFilter
const clouds = texture(models.clouds)
clouds.wrapS = clouds.wrapT = T.RepeatWrapping

export function stage(kind, wall) {
  const scene = new T.Scene(),
    cam = new T.PerspectiveCamera(39, 1, 0.03, 160)
  const day = new T.HemisphereLight(0xe9f5ff, 0xb4a077, 2),
    sun = new T.DirectionalLight(0xffeed3, 2.4)
  scene.add(day, sun)
  const field = kind !== 'core' && kind !== 'motion'
  if (field) sun.position.set(-12, 13, -6)
  else sun.position.set(-6, 10, 5)
  sun.castShadow = true
  Object.assign(sun.shadow.camera, { left: -19, right: 19, bottom: -19, top: 19, near: 0.1, far: 46 })
  sun.shadow.mapSize.set(1536, 1536)
  sun.shadow.bias = -0.00025
  sun.shadow.normalBias = 0.007
  const sky = new T.Mesh(
    new T.SphereGeometry(115, 36, 16),
    new T.ShaderMaterial({
      side: T.BackSide,
      uniforms: { zen: { value: new T.Color() }, horizon: { value: new T.Color() }, clouds: { value: clouds } },
      vertexShader:
        'varying vec3 dir;void main(){dir=position/115.; gl_Position=projectionMatrix*vec4(mat3(viewMatrix)*position,1.);}',
      fragmentShader: `varying vec3 dir;uniform vec3 zen,horizon;uniform sampler2D clouds;void main(){
  float cloud=texture2D(clouds,dir.xz/(1.2+dir.y*3.)).r;
  gl_FragColor=vec4(mix(horizon,zen,smoothstep(-.05,.52,dir.y)*(1.-cloud*.83)),1.);
  #include <colorspace_fragment>
  }`,
    }),
  )
  scene.add(sky)
  scene.fog = new T.FogExp2(0xcfdfdf, 0.033)
  if (kind === 'core') {
    const floor = box(scene, '#b8c7c0', 0, -0.1, 0, 40, 0.2, 40)
    floor.castShadow = false
    const grid = new T.GridHelper(40, 80, 0x728683, 0x728683)
    grid.position.y = 0.002
    grid.material.transparent = true
    grid.material.opacity = 0.28
    scene.add(grid)
  } else terrain(scene, wall, field)
  function light(night) {
    day.intensity = night ? 0.85 : 1.86
    sun.intensity = night ? 0.72 : 2.19
    sun.color.set(night ? 0x9cb8ff : 0xffeed5)
    day.color.set(night ? 0x608bd4 : 0xfffbf7)
    scene.fog.color.set(night ? 0x21354e : 0xd2e3df)
    sky.material.uniforms.zen.value.set(night ? 0x071123 : 0x327bc9)
    sky.material.uniforms.horizon.value.copy(scene.fog.color)
  }
  return { scene, cam, light }
}
function terrain(scene, wall, field) {
  rand(448)
  const blocks = []
  function block(x, y, z, w, h, d, tile, tint = '#ffffff') {
    blocks.push({ x, y, z, w, h, d, tile, tint })
  }
  function bank(x, h, z, w, depth, d) {
    block(x, h - 0.5 * depth - 0.08, z, w, depth - 0.16, d, 2)
    block(x, h - 0.08, z, w, 0.16, d, 0, '#a9d976')
  }
  for (let x = -21; x <= 21; x++)
    for (let z = -24; z <= 14; z++) {
      const far = Math.max(0, Math.abs(x) - 8, Math.abs(z) - 9)
      const h = Math.floor(far * (0.22 + 0.18 * Math.sin(x * 0.32 + z * 0.3)))
      bank(x, h, z, 1, 2, 1)
      if (far > 1 && rand() < 0.085 && (x > 0 || z < 10)) {
        const height = 2 + Math.floor(rand() * 3)
        block(x, h + height / 2, z, 0.64, height, 0.64, 20)
        for (let j = 0; j < 4; j++) {
          const size = 3.8 - 0.82 * j
          block(x, h + height + j * 0.85, z, size, 1, size, 52, ['#578160', '#669654', '#78a955', '#8db75f'][j])
        }
      }
    }
  for (let i = 0; i < 128; i++) {
    const a = rand() * Math.PI * 2,
      d = 35 + rand() * 18,
      h = 3 + Math.floor(6 * (1 + Math.cos(5 * a)) + rand() * 4)
    block(d * Math.sin(a), h * 0.5 - 2, d * Math.cos(a), 7, h, 7, 1, '#718786')
  }
  block(0, -1.43, 0, 150, 0.5, 150, 189, '#5b94a8')
  if (field) {
    const start = blocks.length
    for (let [x, h] of [
      [-6, 2],
      [-5, 2],
      [-4, 1],
      [-3, 0.5],
    ])
      bank(x, h, 5, 1, h, 4)
    for (let x of [1.5, 4.5]) {
      block(x, 1.5, 6, 0.6, 3, 0.8, 6, '#becbcd')
      for (let y of [0.25, 2.75]) block(x, y, 6, 0.85, 0.5, 1, 54, '#a6afb9')
    }
    block(3, 3.24, 6, 4.6, 0.48, 1.2, 54)
    block(3, 3.56, 6, 4.8, 0.16, 1.32, 6)
    block(6, 0.65, 1, 3, 1.3, 2, 4)
    // The floor is flat inside the boundary. Above it, measure clearance from the same blocks we draw.
    if (wall) {
      const solids = blocks.slice(start)
      wall.mat.defines.SOLIDS = solids.length
      wall.mat.uniforms.centers = { value: solids.map(({ x, y, z }) => new T.Vector3(x, y, z)) }
      wall.mat.uniforms.extents = { value: solids.map(({ w, h, d }) => new T.Vector3(w, h, d).multiplyScalar(0.5)) }
    }
    scene.fog.density = 0.021
  }
  const geometry = new T.BoxGeometry()
  geometry.setAttribute(
    'tile',
    new T.InstancedBufferAttribute(
      Float32Array.from(blocks, (b) => b.tile),
      1,
    ),
  )
  const material = new T.MeshLambertMaterial({ map: atlas, alphaTest: 0.45 })
  material.onBeforeCompile = (shader) => {
    // Map in block units so stretched boxes still have one atlas tile per metre.
    const vars = 'varying vec3 fieldPos; varying vec2 tileUV; varying vec2 tileCell;\n'
    shader.vertexShader =
      vars +
      'attribute float tile;\n' +
      shader.vertexShader.replace(
        '#include <project_vertex>',
        `
      fieldPos=(modelMatrix*instanceMatrix*vec4(transformed,1.)).xyz;
      tileUV=abs(normal.y)>.5 ? fieldPos.xz : vec2(abs(normal.x)>.5 ? fieldPos.z : fieldPos.x,-fieldPos.y);
      tileCell=vec2(mod(tile,16.),floor(tile/16.));
      #include <project_vertex>`,
      )
    shader.fragmentShader =
      vars +
      shader.fragmentShader.replace(
        '#include <map_fragment>',
        `
      vec2 coords=(tileCell+fract(tileUV+.5))/16.;
      diffuseColor *= textureGrad(map,coords,clamp(dFdx(tileUV),-.5,.5)/16.,clamp(dFdy(tileUV),-.5,.5)/16.);
    `,
      )
    if (wall) contactLines(shader, wall.palette)
  }
  material.customProgramCacheKey = () => (wall ? 'boundary' : 'terrain')
  const mesh = new T.InstancedMesh(geometry, material, blocks.length)
  blocks.forEach(({ x, y, z, w, h, d, tint }, i) => {
    mesh.setMatrixAt(i, new T.Matrix4().makeScale(w, h, d).setPosition(x, y, z))
    mesh.setColorAt(i, new T.Color(tint))
  })
  mesh.receiveShadow = mesh.castShadow = true
  scene.add(mesh)
}

// All six faces and every solid use the same world-space bounds.
const radius = 6
const shell = new T.BoxGeometry(2 * radius, 2 * radius, 2 * radius)
export const stops = [14, 6, 2, -2]
const outline = `
  uniform vec3 boundaryColor;
  uniform float ledAlpha,glowGain;
  float wrap(float x,float s){return mod(x+s*.5,s)-s*.5;}
  float nearDetail(vec3 pos){return 1.-smoothstep(2.3,7.5,distance(cameraPosition,pos));}
  const float R = ${radius.toFixed(1)};
  float stroke(float d, float width, float pixel) {
    return 1.-smoothstep(width,width+pixel,abs(d));
  }
`
function contactLines(shader, palette) {
  Object.assign(shader.uniforms, palette)
  shader.fragmentShader =
    outline +
    shader.fragmentShader.replace(
      '#include <fog_fragment>',
      `
    #include <fog_fragment>
    vec3 q=abs(fieldPos);
    float dist=max(max(q.x,q.y),q.z)-R;
    float px=clamp(fwidth(dist),.0003,.16);
    float core=stroke(dist,.004,px*1.25);
    float falloff=exp(-abs(dist)*12.);
    vec3 hue=linearToOutputTexel(vec4(boundaryColor,1.)).rgb;
    vec3 light=hue*ledAlpha*glowGain*(.27*falloff+.32*exp(-abs(dist)*48.));
    gl_FragColor.rgb=mix(gl_FragColor.rgb+light,mix(vec3(1.),hue,.46*ledAlpha),core);
  `,
    )
}
// One equal-size slot per protocol. A 48-unit glyph occupies 18 cm of its 25 cm slot.
function decal(active) {
  const c = document.createElement('canvas')
  c.width = 200 * active.length
  c.height = 200
  const ctx = c.getContext('2d')
  active.forEach(({ path }, i) => {
    ctx.setTransform(3, 0, 0, 3, i * 200 + 28, 28)
    ctx.fill(new Path2D(path), 'evenodd')
  })
  return new T.CanvasTexture(c)
}
// Sum channels before rounding so selection order cannot change the result.
export function boundaryColors(colors) {
  if (!colors.length) return []
  const sum = [0, 0, 0]
  const light = new T.Color(0)
  for (const hex of colors) {
    for (let i = 0; i < 3; i++) sum[i] += parseInt(hex.slice(1 + 2 * i, 3 + 2 * i), 16)
    light.add(new T.Color(hex))
  }
  const byte = (v) => Math.round(v).toString(16).padStart(2, '0')
  const scale = (factor, divisor) => sum.map((v) => byte((v * factor) / divisor)).join('')
  light.multiplyScalar(1 / colors.length)
  const linear = light.getHexString()
  // Keep the RGB proportions, but take the peak from the mean light instead of forcing it to full power.
  const peak = Math.max(...sum)
  const limit = Math.round(255 * Math.max(...light.convertLinearToSRGB().toArray()))
  return [scale(1, colors.length), linear, scale(255, peak), scale(limit, peak)].map((hex) => '#' + hex.toUpperCase())
}
function screen(state, active, color) {
  const extra = active.length * state.copies - 1
  const palette = {
    boundaryColor: { value: new T.Color(color) },
    ledAlpha: { value: state.opacity / 100 },
    glowGain: { value: 1 + (0.6 * extra) / (extra + 16) },
  }
  const mat = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: T.DoubleSide,
    uniforms: {
      ...palette,
      time: { value: 0 },
      squares: { value: false },
      night: { value: false },
      glyphs: { value: decal(active) },
    },
    vertexShader: `
      varying vec2 plane;
      varying vec3 world;
      void main(){
        plane=uv-.5;
        world=position;
        gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);
      }`,
    fragmentShader: `
      ${outline}
      varying vec2 plane;
      varying vec3 world;
      uniform sampler2D glyphs;
      uniform float time;
      uniform bool squares,night;
      uniform vec3 centers[SOLIDS],extents[SOLIDS];

      float motif(vec2 p){
        vec2 q=mod(p,vec2(2.,1.5))-vec2(1.,.75);
        if(!gl_FrontFacing) q.x=-q.x;
        vec2 size=vec2(textureSize(glyphs,0))/800.;
        return texture2D(glyphs,clamp(q/size+.5,0.,1.)).a;
      }
      float clearance(){
        float d=world.y;
        for(int i=0;i<SOLIDS;i++){
          vec3 q=abs(world-centers[i])-extents[i];
          d=min(d,max(q.x,max(q.y,q.z)));
        }
        return max(d,0.);
      }
      void main(){
        vec2 p=plane*2.*R;
        vec2 px=max(fwidth(p),vec2(.0001));
        vec2 rim=R-abs(p);
        float edge=min(rim.x,rim.y);
        float corner=rim.x+rim.y;
        float solid=clearance();
        float gap=min(solid,edge);
        float aa=clamp(fwidth(gap),.001,.07);
        float detail=nearDetail(world);
        vec3 color=vec3(.73,.8,.86);
        float alpha;
        if(squares){
          // One heavy line and one fine line per 25 cm, with pixel-sized antialiasing.
          vec2 d=abs(mod(p+.125,.25)-.125);
          vec2 halfWidth=mix(vec2(.000225)+px*.41,vec2(.0003)+px*1.1,step(d,vec2(.0625)));
          d=min(d,.125-d);
          vec2 g=(1.-smoothstep(halfWidth-px*.55,halfWidth+px*.55,d))*(1.-smoothstep(.015,.056,px));
          alpha=(night?.046:.077)+detail*.102*max(g.x,g.y);
        }else{
          alpha=night?.031:.053;
          float dy=wrap(p.y-.36*time,3.);
          float sweep=exp(-abs(dy)*7.)*smoothstep(-.012,.0,dy);
          alpha+=.073*sweep+.16*stroke(dy,.001,clamp(px.y,.001,.036));
        }
        // Fade from a near-white filament to the protocol tint, then clear glass.
        float spine=stroke(gap,.003,aa*1.3);
        float glow=exp(-gap*22.);
        float veil=exp(-gap*4.2);
        float phase=wrap(p.x-p.y,.096);
        float hatch=stroke(phase,.013,aa)*(1.-smoothstep(.015,.05,aa));
        float feather=exp(-gap*8.)*smoothstep(.012,.04,gap);
        float bracket=stroke(corner-.36,.006,aa)*smoothstep(.015,.05,edge);
        float fine=(hatch*.54*feather+stroke(gap-.072,.001,aa)*.15)*detail;
        float energy=(.32*veil+.44*glow)*glowGain+fine;
        float tip=exp(-corner*3.)*.52+bracket*.54;
        float hot=max(spine,tip);
        color=mix(color,boundaryColor,smoothstep(0.,.12,energy*ledAlpha));
        color=mix(color,vec3(1.),.75*hot+.2*glow);
        alpha=max(alpha,max(.95*hot,min(1.,energy*ledAlpha*(night?.76:1.))));
        float ink=motif(p)*detail*smoothstep(.14,.31,gap);
        color=mix(color,vec3(.95,.97,.96),ink);
        gl_FragColor=vec4(color,max(alpha,ink*(night?.49:.67)));
        #include <colorspace_fragment>
      }`,
  })
  mat.addEventListener('dispose', () => mat.uniforms.glyphs.value.dispose())
  return { mat, palette }
}

export function display(index, kind, state, active, color) {
  const i = kind === 'core' ? index : state.core
  const hero = kind === 'core'
  const wall = hero || !active.length ? null : screen(state, active, color)
  const { scene, cam, light } = stage(kind, wall)
  const { root, parts, spin } = core(i)
  scene.add(root)
  const scale = i === 2 ? 2.5 : 1
  const wide = kind === 'scene'
  if (wall) scene.add(new T.Mesh(shell, wall.mat))
  const lamp = new T.PointLight(accents[i], 1, scale * 2.3)
  scene.add(lamp)
  const view = { turn: 0, tilt: 0, zoom: 1 }
  function run(t) {
    const { night, explode, distance } = state
    light(night)
    const exp = hero && explode ? 1 : 0
    const a = (i === 1 ? 0.323 : 0.56) + view.turn + 0.065 * Math.sin(t * 0.9),
      d = scale * (hero ? 2.53 : 1)
    root.rotation.y = hero ? a : -0.21
    for (const [g, y] of parts) g.position.y = y * exp * scale * 0.82
    spin.rotation.y = i === 1 ? t * 0.89 : 0.24 * Math.sin(t)
    if (i > 0) spin.position.y = (i === 1 ? 0.527 : 1.18) + 0.018 * scale * Math.sin(t * 2) + exp * 0.325 * scale
    lamp.position.copy(root.position)
    lamp.position.y += i === 0 ? 1.17 : spin.position.y
    lamp.intensity = (night ? 1.1 : 0.38) * scale * (0.92 + 0.12 * Math.sin(t * 2.3))
    if (hero) {
      const pitch = (i === 1 ? 0.2 : 0.31) + view.tilt,
        focus = scale * (0.404 + exp * 0.35),
        r = d * (1 + exp * 0.42) * view.zoom * Math.max(1, 1.17 / cam.aspect)
      cam.position.set(0, focus + Math.sin(pitch) * r, Math.cos(pitch) * r)
      cam.lookAt(0, focus, 0)
    } else {
      if (wall) {
        wall.palette.ledAlpha.value = state.opacity / 100
        wall.mat.uniforms.time.value = t
        wall.mat.uniforms.night.value = night
        wall.mat.uniforms.squares.value = state.pattern === 1
      }
      const gap = wide ? distance : kind === 'field' ? stops[index] : 2.6
      const far = T.MathUtils.smoothstep(gap, 2, 15)
      const retreat = Math.max(0, gap - 14)
      cam.position.set(-0.72 - 10 * far - 0.5 * retreat, 1.6 + 10.5 * far + 0.55 * retreat, radius + gap)
      cam.lookAt(0, 0.78 + 1.63 * far, 0)
      if (wide && state.viewpoint === 1) {
        cam.position.set(1.2 - radius, radius - 0.95, radius + gap)
        cam.lookAt(0.65 - radius, radius - 0.8, 0)
      }
      cam.rotateY(-view.turn)
      cam.rotateX(view.tilt)
      cam.fov = (55 - 12 * far) * view.zoom
    }
  }
  return { scene, cam, view, run }
}
