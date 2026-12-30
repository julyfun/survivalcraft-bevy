import * as T from 'three'
import { box, accents, core } from './cores.js'
import { icons } from './icons.js'
const rand = T.MathUtils.seededRandom

export function stage(kind) {
  const scene = new T.Scene(),
    cam = new T.PerspectiveCamera(39, 1, 0.03, 160)
  const day = new T.HemisphereLight(0xe9f5ff, 0xb4a077, 2),
    sun = new T.DirectionalLight(0xffeed3, 2.4)
  scene.add(day, sun)
  sun.position.set(-6, 10, 5)
  sun.castShadow = true
  Object.assign(sun.shadow.camera, { left: -6, right: 6, bottom: -6, top: 6, near: 0.1, far: 30 })
  sun.shadow.mapSize.set(1024, 1024)
  sun.shadow.bias = -0.00025
  sun.shadow.normalBias = 0.007
  const sky = new T.Mesh(
    new T.SphereGeometry(115, 36, 16),
    new T.ShaderMaterial({
      side: T.BackSide,
      uniforms: { zen: { value: new T.Color() }, horizon: { value: new T.Color() } },
      vertexShader:
        'varying float h;void main(){h=position.y/115.; gl_Position=projectionMatrix*vec4(mat3(viewMatrix)*position,1.);}',
      fragmentShader: `varying float h;uniform vec3 zen,horizon;void main(){
  gl_FragColor=vec4(mix(horizon,zen,smoothstep(-.04,.62,h)),1.);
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
  } else terrain(scene, kind !== 'motion')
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
function terrain(scene, field) {
  rand(448)
  const blocks = []
  function b(x, y, z, w, h, d, c) {
    blocks.push([x, y, z, w, h, d, c])
  }
  const grass = ['#7eaa48', '#87ae50', '#83a64c', '#89ae52', '#7fa74c']
  for (let x = -17; x <= 17; x++)
    for (let z = -19; z <= 12; z++) {
      const far = Math.max(0, Math.abs(x) - 8, Math.abs(z) - 9)
      const y = Math.floor(far * (0.27 + 0.25 * Math.sin(x * 0.32 + z * 0.3)))
      b(x, y - 1.22, z, 1, 2, 1, '#866244')
      b(x, y - 0.11, z, 1, 0.22, 1, grass[Math.floor(rand() * 5)])
      if (far > 1 && rand() < 0.052) {
        const h = 1 + Math.floor(rand() * 3)
        b(x, y + h / 2, z, 0.61, h, 0.61, '#654833')
        for (let j = 0; j < 4; j++)
          b(x, y + h + j * 0.85, z, 3.3 - j * 0.71, 1, 3.3 - j * 0.71, ['#345d37', '#497235', '#5c8c3b', '#69973e'][j])
      } else if (far > 0.1 || Math.abs(x) > 3 || Math.abs(z) > 2) {
        if (rand() < 0.39) {
          const h = rand() * 0.21 + 0.11
          b(x + 0.1, y + h * 0.5, z, 0.054, h, 0.051, '#608834')
          b(x + 0.18, y + h * 0.3, z, 0.048, h * 0.6, 0.056, '#a4bb4a')
          if (rand() < 0.22) b(x + 0.1, y + h, z, 0.12, 0.08, 0.12, rand() < 0.6 ? '#ffe580' : '#fffbef')
        }
      }
    }
  for (let i = 0; i < 110; i++) {
    const a = rand() * Math.PI * 2,
      d = 24 + rand() * 20,
      h = 4 + Math.floor(rand() * 14)
    b(d * Math.sin(a), h * 0.5 - 2, d * Math.cos(a), 6, h, 6, '#557962')
  }
  for (let i = 0; i < 28; i++)
    b((rand() - 0.5) * 65, 10 + rand() * 8, -18 - rand() * 32, 4 + rand() * 12, 0.38, 3 + rand() * 6, '#f4fbff')
  for (let i = 0; i < 420; i++)
    b(rand() * 12 - 6, 0.003, rand() * 10 - 5, 0.06 + rand() * 0.09, 0.006, 0.06, rand() < 0.5 ? '#97b85a' : '#709444')
  if (field) {
    b(0, -1.43, 0, 150, 0.5, 150, '#548997')
    // A stepped bank and an open gantry cut through the front face.
    for (let [x, h] of [
      [-6, 2],
      [-5, 2],
      [-4, 1],
      [-3, 0.5],
    ]) {
      b(x, h / 2 - 0.1, 5, 1, h - 0.2, 4, '#946e4a')
      b(x, h - 0.1, 5, 1, 0.2, 4, '#7ea84d')
    }
    for (let x of [1.5, 4.5]) {
      b(x, 1.5, 6, 0.6, 3, 0.8, '#56677a')
      for (let y of [0.25, 2.75]) b(x, y, 6, 0.85, 0.5, 1, '#344454')
    }
    b(3, 3.24, 6, 4.6, 0.48, 1.2, '#92a3ac')
    b(3, 3.56, 6, 4.8, 0.16, 1.32, '#344454')
    b(6, 0.65, 1, 3, 1.3, 2, '#8f6941')
    scene.fog.density = 0.018
  }
  const noise = Uint8Array.from({ length: 32 * 32 }, () => 182 + rand() * 73)
  const tex = new T.DataTexture(Uint8Array.from(Array.from(noise).flatMap((p) => [p, p, p, 255])), 32, 32)
  tex.needsUpdate = true
  tex.magFilter = T.NearestFilter
  tex.minFilter = T.LinearMipmapLinearFilter
  tex.generateMipmaps = true
  const mesh = new T.InstancedMesh(new T.BoxGeometry(), new T.MeshLambertMaterial({ map: tex }), blocks.length)
  if (field) mesh.material.onBeforeCompile = contactLines
  blocks.forEach(([x, y, z, w, h, d, c], i) => {
    mesh.setMatrixAt(i, new T.Matrix4().makeScale(w, h, d).setPosition(x, y, z))
    mesh.setColorAt(i, new T.Color(c))
  })
  mesh.receiveShadow = true
  mesh.castShadow = true
  scene.add(mesh)
}
function iconMap(icon) {
  const c = document.createElement('canvas')
  c.width = c.height = 128
  const ctx = c.getContext('2d'),
    tex = new T.CanvasTexture(c),
    img = new Image()
  img.onload = () => {
    ctx.drawImage(img, 0, 0, 128, 128)
    tex.needsUpdate = true
  }
  img.src = 'data:image/svg+xml,' + encodeURIComponent(icons[icon].replaceAll('currentColor', 'white'))
  return tex
}
const logos = icons.map((_, i) => iconMap(i))
// All six faces and every solid use the same world-space bounds.
const radius = 6
const shell = new T.BoxGeometry(2 * radius, 2 * radius, 2 * radius)
export const stops = [14, 6, 2, -2]
const outline = `
  const float R = ${radius.toFixed(1)};
  const vec3 amber = vec3(1.,.72,.035);
  const vec3 ivory = vec3(1.,.98,.65);
  float stroke(float d, float width, float pixel) {
    return 1.-smoothstep(width, width+pixel, abs(d));
  }
`
function contactLines(shader) {
  shader.vertexShader =
    'varying vec3 fieldPos;\n' +
    shader.vertexShader.replace(
      '#include <project_vertex>',
      'fieldPos = (modelMatrix * instanceMatrix * vec4(transformed,1.)).xyz;\n#include <project_vertex>',
    )
  shader.fragmentShader =
    'varying vec3 fieldPos;\n' +
    outline +
    shader.fragmentShader.replace(
      '#include <fog_fragment>',
      `#include <fog_fragment>
    vec3 q = abs(fieldPos);
    float d = abs(max(max(q.x,q.y),q.z) - R);
    float px = clamp(fwidth(d), .001, .15);
    float band = stroke(d,.032,px);
    float trim = stroke(d-.071,.006,px*.7);
    float core = stroke(d,.009,px*.42);
    gl_FragColor.rgb = mix(gl_FragColor.rgb,amber, .38*exp(-d*9.));
    gl_FragColor.rgb = mix(gl_FragColor.rgb,mix(amber,ivory,core),max(band,.78*trim));
    `,
    )
}
function lettering() {
  const c = document.createElement('canvas')
  c.width = 768
  c.height = 256
  const ctx = c.getContext('2d')
  ctx.fillStyle = 'white'
  ctx.textAlign = 'center'
  ctx.font = '900 146px "Microsoft YaHei",sans-serif'
  ctx.fillText('快速上膛', 384, 145)
  ctx.fillStyle = '#22dfff'
  ctx.font = '900 62px Arial'
  ctx.fillText('QUICK  RELOAD', 384, 222)
  for (const x of [100, 650]) ctx.fillRect(x, 178, 18, 44)
  return new T.CanvasTexture(c)
}
const sign = lettering()
function screen(state) {
  return new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: T.DoubleSide,
    uniforms: {
      time: { value: 0 },
      squares: { value: false },
      tint: { value: new T.Color(accents[state.field]) },
      logo: { value: logos[state.icon] },
      labelMap: { value: sign },
    },
    vertexShader: `
      varying vec2 plane;
      varying vec3 world;
      void main(){
        plane = uv-.5;
        world = position;
        gl_Position = projectionMatrix*modelViewMatrix*vec4(position,1.);
      }`,
    fragmentShader: `
      ${outline}
      varying vec2 plane;
      varying vec3 world;
      uniform vec3 tint;
      uniform sampler2D logo, labelMap;
      uniform float time;
      uniform bool squares;
      float wrap(float x, float spacing) {return mod(x+spacing*.5,spacing)-spacing*.5;}
      float grid(vec2 p,float size,vec2 px){
        vec2 d=abs(mod(p+size*.5,size)-size*.5);
        vec2 lines=(1.-smoothstep(vec2(.002),vec2(.002)+px,d))*(1.-smoothstep(size*.12,size*.46,px));
        return max(lines.x,lines.y);
      }
      void main(){
        vec2 p=plane*2.*R;
        vec2 px=max(fwidth(p),vec2(.0001));
        vec2 rim=R-abs(p);
        float edge=min(rim.x,rim.y);
        float aa=clamp(fwidth(edge),.001,.14);
        float joint=1.-smoothstep(.34,.38,max(rim.x,rim.y));
        float rail=stroke(edge,.017+.027*joint,aa*1.45);
        float trim=stroke(edge-.097,.006,aa*.65);
        float detail=1.-smoothstep(2.3,7.5,distance(cameraPosition,world));
        if(!gl_FrontFacing)p.x=-p.x;
        vec3 color=tint;
        float alpha=.086;
        float ink=0.;
        if(squares){
          float small=grid(p,.125,px);
          float major=grid(p,.625,px);
          float spark=step(.966,fract(sin(dot(floor(p/.125),vec2(12.9,78.2)))*431.7));
          alpha+=detail*(small*.128+major*.06+spark*.045);
          color=mix(tint,vec3(.90,.98,1.),small*.75*detail);
          vec2 uv=vec2(wrap(p.x+.5,4.),wrap(p.y-1.96,2.4));
          vec2 letter=vec2((uv.x-.29)/2.01,uv.y/.67)+.5;
          vec4 label=texture2D(labelMap,clamp(letter,0.,1.));
          float mask=label.a*step(max(abs(letter.x-.5),abs(letter.y-.5)),.5);
          vec2 badge=(uv+vec2(.89,0.))/.61;
          float icon=texture2D(logo,badge+.5).a*step(max(abs(badge.x),abs(badge.y)),.5);
          float dither=grid(p,.026,px);
          ink=detail*max(icon,mask)*(.98-.34*dither);
          color=mix(color,mix(label.rgb,vec3(1.),icon),ink);
        }else{
          float dy=wrap(p.y-.54*time,3.);
          float sweep=exp(-5.*abs(dy));
          alpha+=.115*sweep+.18*stroke(dy,.005,min(.055,px.y));
          alpha+=detail*(.11*grid(p,.5,px)+.1*grid(p,2.,px));
          vec2 uv=vec2(wrap(p.x+1.,2.),wrap(p.y-1.18,3.));
          float r=length(uv);
          float icon=texture2D(logo,uv/.385+.5).a*step(r,.23);
          float band=stroke(uv.y,.001,min(.03,px.y))*step(.29,r);
          alpha+=detail*(.36*band+.51*stroke(r-.268,.007,min(.028,fwidth(r))));
          ink=detail*icon;
          color=mix(tint,vec3(1.),max(ink,.54*sweep));
        }
        float frame=max(rail,trim*.72);
        color=mix(color,amber,.63*exp(-edge*10.));
        color=mix(color,mix(amber,ivory,.25+.58*joint),frame);
        alpha=max(alpha+.26*exp(-edge*10.),max(ink,frame));
        gl_FragColor=vec4(color,min(1.,alpha));
        #include <colorspace_fragment>
      }`,
  })
}

export function display(index, kind, state) {
  const i = kind === 'core' ? index : state.core
  const hero = kind === 'core',
    { scene, cam, light } = stage(kind)
  const { root, parts, spin } = core(i)
  scene.add(root)
  const scale = i === 2 ? 2.5 : 1
  const wide = kind === 'scene'
  const mat = hero ? null : screen(state)
  if (!hero) scene.add(new T.Mesh(shell, mat))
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
      mat.uniforms.time.value = t
      mat.uniforms.squares.value = state.pattern === 1
      const gap = wide ? distance : kind === 'field' ? stops[index] : 2.6
      const far = T.MathUtils.smoothstep(gap, 2, 15)
      const retreat = Math.max(0, gap - 14)
      cam.position.set(-0.72 - 10 * far - 0.5 * retreat, 1.6 + 10.5 * far + 0.55 * retreat, radius + gap)
      cam.lookAt(0, 0.78 + 1.63 * far, 0)
      cam.rotateY(-view.turn)
      cam.rotateX(view.tilt)
      cam.fov = (55 - 12 * far) * view.zoom
    }
  }
  return { scene, cam, view, run }
}
