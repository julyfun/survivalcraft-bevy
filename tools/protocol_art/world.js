import * as T from 'three'
import { box, accents, core } from './cores.js'
import { protocols } from './icons.js'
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
  if (wall) sun.position.set(-12, 13, -6)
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
  } else terrain(scene, wall)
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
function terrain(scene, wall) {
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
  if (wall) {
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
    const solids = blocks.slice(start)
    wall.mat.defines.SOLIDS = solids.length
    wall.mat.uniforms.centers = { value: solids.map(({ x, y, z }) => new T.Vector3(x, y, z)) }
    wall.mat.uniforms.extents = { value: solids.map(({ w, h, d }) => new T.Vector3(w, h, d).multiplyScalar(0.5)) }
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
  uniform vec3 tones[4];
  uniform float segments;
  vec3 boundary(vec3 pos) {
    float t = fract((pos.x + pos.y + pos.z) / 6.);
    return tones[int(t * segments)];
  }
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
    float fine=nearDetail(fieldPos);
    float axis=fieldPos.x+fieldPos.y+fieldPos.z;
    float normalCoord=q.x>=q.z ? fieldPos.x : fieldPos.z;
    if(q.y>max(q.x,q.z)) normalCoord=fieldPos.y;
    float tangent=axis-normalCoord;
    float key=abs(wrap(tangent,1.));
    float tab=stroke(key,.048,px)*stroke(dist-.065,.055,px);
    float teeth=stroke(wrap(tangent,.125),.006,px)*stroke(dist-.04,.024,px);
    float line=stroke(dist,.009,px*1.3);
    vec3 rim=linearToOutputTexel(vec4(boundary(fieldPos),1.)).rgb;
    vec3 base=gl_FragColor.rgb*(1.-.36*fine*stroke(dist,.105,px));
    base+=rim*(.24*exp(-abs(dist)*16.));
    float outside=max(tab,teeth*.73)*fine;
    gl_FragColor.rgb=mix(base,mix(rim,vec3(1.),.27*line),max(line,outside));
  `,
    )
}
function iconAtlas(active) {
  const c = document.createElement('canvas')
  c.width = 144 * active.length
  c.height = 144
  const ctx = c.getContext('2d')
  ctx.scale(3, 3)
  active.forEach(({ path }) => {
    ctx.fill(new Path2D(path), 'evenodd')
    ctx.translate(48, 0)
  })
  return new T.CanvasTexture(c)
}
function screen(state) {
  const active = protocols(state.icon).filter((_, i) => state.types.includes(i))
  const tones = active.map((p) => new T.Color(p.color))
  const palette = {
    tones: { value: Array.from({ length: 4 }, (_, i) => tones[i % active.length]) },
    segments: { value: state.striped ? active.length : 1 },
  }
  const mat = new T.ShaderMaterial({
    transparent: true,
    depthWrite: false,
    side: T.DoubleSide,
    uniforms: {
      ...palette,
      count: { value: active.length },
      time: { value: 0 },
      squares: { value: false },
      night: { value: false },
      style: { value: state.layout },
      glyphs: { value: iconAtlas(active) },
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
      uniform float count;
      uniform sampler2D glyphs;
      uniform float time;
      uniform bool squares,night;
      uniform int style;
      uniform vec3 centers[SOLIDS],extents[SOLIDS];

      float glyph(vec2 uv,float id){
        if(!gl_FrontFacing) uv.x=-uv.x;
        vec2 st=clamp(uv+.5,0.,1.);
        st.x=(st.x+mod(id,count))/count;
        return texture2D(glyphs,st).a*step(max(abs(uv.x),abs(uv.y)),.5);
      }
      float motif(vec2 p,vec2 px){
        if(style==0){
          // A narrow register of instruments, below the normal line of sight.
          vec2 q=vec2(wrap(p.x+.75,3.),wrap(p.y-.875,3.));
          float slot=q.x/.255+.5*count;
          float id=clamp(floor(slot),0.,count-1.);
          float mark=glyph(vec2((slot-id-.5)*.255,q.y)/.183,id);
          float u=abs(q.x)-count*.1275;
          float scale=stroke(q.y,0.,px.y)*.38;
          float ticks=stroke(wrap(u,.125),.003,px.x)*stroke(q.y,.018,px.y);
          float bar=stroke(u-.084,.009,px.x)*stroke(q.y,.059,px.y);
          return max(mark,max(bar,.62*step(.12,u)*max(scale,ticks)));
        }
        if(style==1){
          // Upright symbols sit in breaks in the diagonal dashes.
          vec2 q=vec2(p.x+.375,p.y-p.x*.5);
          float row=floor(q.y/1.5);
          q.x+=row*.75;
          float id=floor(q.x/1.5)+row*2.;
          q=mod(q,1.5)-.75;
          vec2 d=vec2(q.x,q.y+.5*q.x);
          float mark=glyph(d/.205,id);
          float slash=stroke(q.y,.015,px.y)*stroke(wrap(q.x,.09),.018,px.x);
          float echoes=step(.18,abs(q.x))*step(abs(q.x),.42);
          float guide=stroke(q.y,0.,px.y)*step(.47,abs(q.x));
          return max(mark,max(.64*slash*echoes,.27*guide));
        }
        // Narrow service markings leave large, uninterrupted windows.
        vec2 q=vec2(wrap(p.x+1.35,2.),wrap(p.y-1.45,3.));
        float slot=-q.y/.27+.5*count;
        float id=clamp(floor(slot),0.,count-1.);
        float mark=glyph(vec2(q.x,(.5+id-slot)*.27)/.19,id);
        float u=abs(q.y)-count*.135;
        float tick=stroke(wrap(u,.125),.002,px.y)*stroke(q.x,.026,px.x);
        float rule=stroke(q.x,.001,px.x)*.38;
        float cap=stroke(u-.095,.022,px.y)*stroke(q.x,.022,px.x);
        return max(mark,max(cap,step(.12,u)*max(.64*tick,rule)));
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
        float along=max(rim.x,rim.y);
        float solid=clearance();
        float gap=min(solid,edge);
        float aa=clamp(fwidth(gap),.001,.07);
        float detail=nearDetail(world);
        vec3 line=boundary(world);
        vec3 color=mix(tones[0],vec3(1.),.38);
        if(segments>1.) color=vec3(.69,.78,.83);
        float alpha=night?.046:.077;
        if(squares){
          vec2 d=abs(mod(p+.0625,.125)-.0625);
          vec2 g=(1.-smoothstep(vec2(.0003),px*1.1+vec2(.0003),d))*(1.-smoothstep(.015,.056,px));
          float grid=max(g.x,g.y);
          alpha+=detail*.102*grid;
        }else{
          float dy=wrap(p.y-.36*time,3.);
          float sweep=exp(-abs(dy)*7.)*smoothstep(-.012,.0,dy);
          alpha+=.073*sweep+.16*stroke(dy,.001,clamp(px.y,.001,.036));
        }
        float ink=motif(p,px)*detail*smoothstep(.16,.29,gap);
        color=mix(color,vec3(.94,.96,.95),ink);
        alpha=max(alpha,ink*(night?.58:.78));

        // A continuous spine, a recessed stripe and registration marks at metre intervals.
        float spine=stroke(gap,.009,aa*1.35);
        float band=stroke(gap-.086,.05,aa);
        float phase=wrap(p.x-p.y,1.);
        float stripe=stroke(wrap(phase,.125),.025,aa);
        float index=stroke(phase,.066,aa);
        float corner=1.-smoothstep(.49,.51,along+edge);
        float blade=stroke(gap-.166,.002,aa);
        float cornerPin=stroke(along+edge-.57,.022,aa);
        float hatch=band*max(stripe*.76,index);
        float face=max(hatch,blade*.72)*detail;
        float brace=stroke(edge-.076,.06,aa)*max(corner,cornerPin);
        float bevel=stroke(along+edge-.335,.025,aa)*step(.11,edge);
        face=max(face,max(brace,bevel));
        float tint=max(.27*exp(-gap*10.),band*detail*.32);
        color=mix(color,vec3(.017,.028,.036),band*detail);
        color=mix(color,line,max(tint,sqrt(face)));
        color=mix(color,mix(line,vec3(1.),.39),spine);
        alpha=max(alpha,max(tint,max(spine*.96,face*.93)));
        gl_FragColor=vec4(color,alpha);
        #include <colorspace_fragment>
      }`,
  })
  mat.addEventListener('dispose', () => mat.uniforms.glyphs.value.dispose())
  return { mat, palette }
}

export function display(index, kind, state) {
  const i = kind === 'core' ? index : state.core
  const hero = kind === 'core'
  const wall = hero ? null : screen(state)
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
      wall.mat.uniforms.time.value = t
      wall.mat.uniforms.night.value = night
      wall.mat.uniforms.squares.value = state.pattern === 1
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
