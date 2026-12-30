import * as T from 'three'
import { box, accents, core } from './cores.js'
import { icons } from './icons.js'
const rand = T.MathUtils.seededRandom

export function stage(studio = false) {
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
        'varying float h;void main(){h=position.y/115.; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',
      fragmentShader: `varying float h;uniform vec3 zen,horizon;void main(){
  gl_FragColor=vec4(mix(horizon,zen,smoothstep(-.04,.62,h)),1.);
  #include <colorspace_fragment>
  }`,
    }),
  )
  scene.add(sky)
  scene.fog = new T.FogExp2(0xcfdfdf, 0.033)
  if (studio) {
    const floor = box(scene, '#b8c7c0', 0, -0.1, 0, 40, 0.2, 40)
    floor.castShadow = false
    const grid = new T.GridHelper(40, 80, 0x728683, 0x728683)
    grid.position.y = 0.002
    grid.material.transparent = true
    grid.material.opacity = 0.28
    scene.add(grid)
  } else terrain(scene)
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
function terrain(scene) {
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
  const noise = Uint8Array.from({ length: 32 * 32 }, () => 182 + rand() * 73)
  const tex = new T.DataTexture(Uint8Array.from(Array.from(noise).flatMap((p) => [p, p, p, 255])), 32, 32)
  tex.needsUpdate = true
  tex.magFilter = T.NearestFilter
  tex.minFilter = T.LinearMipmapLinearFilter
  tex.generateMipmaps = true
  const mesh = new T.InstancedMesh(new T.BoxGeometry(), new T.MeshLambertMaterial({ map: tex }), blocks.length)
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
function screen(i, icon) {
  return new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: T.DoubleSide,
    uniforms: {
      uTime: { value: 0 },
      uAlpha: { value: 1 },
      tint: { value: new T.Color(accents[i]) },
      logo: { value: logos[icon] },
    },
    vertexShader:
      'varying vec2 p;varying vec3 worldPos;void main(){worldPos=(modelMatrix*vec4(position,1.)).xyz;p=uv*vec2(32.,32.);gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.);}',
    fragmentShader: `
 varying vec2 p;varying vec3 worldPos;
 uniform vec3 tint;uniform sampler2D logo;uniform float uTime,uAlpha;
 float line(float x,float w){return 1.-smoothstep(w,w+clamp(fwidth(x),.001,.052),abs(x));}
 float tile(float x,float period){return mod(x+period*.5,period)-period*.5;}
 void main(){
 float x=p.x,y=p.y-16.,t=uTime;
 float alpha=.046,lit=0.;
 float edge=min(x,32.-x);
 float stripe=tile(y-1.17,3.5);
 vec2 uv=vec2(tile(x+1.18,2.),stripe);
 float symbol=texture2D(logo,uv/.43+.5).a*step(max(abs(uv.x),abs(uv.y)),.215);
 if(${i}==0){
  float f=abs(stripe);
  alpha+=.25*step(f,.285)+.7*line(f-.286,.012);
  alpha+=.76*step(f,.19)*step(.48,abs(uv.x))*step(.17,tile(x-.47*stripe-t*.09,.34)+.17);
  alpha+=.62*line(y-.07,.018)+.18*line(tile(x,2.),.003);
  lit=symbol+.7*line(edge,.028);
 }else if(${i}==1){
  float dy=tile(y-t*.48,3.5);
  float sweep=exp(-4.*abs(dy));
  float grid=max(line(tile(x,.5),.003),line(tile(y,.5),.003));
  alpha+=.08*grid+.23*sweep+.42*line(dy,.008)+.2*line(tile(x,2.),.008);
  alpha+=.38*line(stripe,.003)*step(.3,abs(uv.x))+.7*line(y-.025,.018);
  alpha+=.35*line(length(uv)-.291,.008);
  lit=symbol+.85*line(edge,.021)+.32*sweep;
 }else{
  float dia=abs(uv.x)+abs(uv.y);
  float u=tile(x,.25);
  float s=tile(y-t*(.48+.38*sin(floor(x*4.+.5)))-3.*sin(floor(x*4.+.5)),2.6);
  alpha+=.66*line(dia-.4,.012)+.3*line(dia-.473,.004)+.15*line(tile(x,2.),.016);
  alpha+=.68*line(u,.012)*line(s,.056)+.08*line(u,.008);
  alpha+=.48*line(stripe,.01)*step(.46,abs(uv.x))+.77*line(y-.02,.012);
  lit=symbol+.56*line(edge,.032)+.26*exp(-6.*abs(dia-.4));
 }
 alpha+=(.25+.07*sin(t*2.))*exp(-edge*5.)+.16*exp(-abs(y)*2.);
 gl_FragColor=vec4(mix(tint,vec3(1.),min(1.,lit+.04)),clamp(alpha+lit,0.,.98)*uAlpha*(1.-smoothstep(3.,9.,distance(cameraPosition,worldPos))));
 #include <colorspace_fragment>
 }`,
  })
}
export function display(i, kind, state) {
  const hero = kind === 'core',
    { scene, cam, light } = stage(hero)
  const { root, parts, spin } = core(i)
  scene.add(root)
  const scale = i === 2 ? 2.5 : 1
  const wide = kind === 'scene'
  const mat = hero ? null : screen(wide ? state.field : i, kind === 'field' ? i : state.icon)
  if (!hero) {
    const wall = new T.Mesh(new T.PlaneGeometry(32, 32), mat)
    wall.position.set(-13.0, 0, 0.85)
    scene.add(wall)
    const side = wall.clone()
    side.position.set(3, 0, -15.15)
    side.rotation.y = -Math.PI / 2
    scene.add(side)
    root.rotation.y = -0.21
    root.position.set(-0.36, 0, -1.55)
  }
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
      mat.uniforms.uTime.value = t
      mat.uniforms.uAlpha.value = wide ? [0, 0.53, 1, 0.18][distance] : 1
      const depth = wide ? [10, 5.5, 2.96, -0.37][distance] : 3.85
      cam.position.set(-3.12 + view.turn * 1.5, 1.58 + view.tilt * 2, depth)
      cam.lookAt(0.24, i === 2 ? 1.14 : 1.01, -0.79)
      cam.fov = (wide ? 59 : 54) * view.zoom
    }
  }
  return { scene, cam, view, run }
}
