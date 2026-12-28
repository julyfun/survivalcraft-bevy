// The terrain is static. Bake the sun's depth map once for each village.
function villageRenderer(canvas){
  const gl=canvas.getContext('webgl2',{alpha:false,antialias:true});
  if(!gl)throw Error('需要 WebGL 2，请开启硬件加速后刷新');
  function program(vertex,fragment){
    const result=gl.createProgram();
    for(const [type,src] of [[gl.VERTEX_SHADER,vertex],[gl.FRAGMENT_SHADER,fragment]]){
      const shader=gl.createShader(type);
      gl.shaderSource(shader,'#version 300 es\nprecision highp float;\n'+src);
      gl.compileShader(shader);
      if(!gl.getShaderParameter(shader,gl.COMPILE_STATUS))throw Error(gl.getShaderInfoLog(shader));
      gl.attachShader(result,shader);
      gl.deleteShader(shader);
    }
    gl.linkProgram(result);
    if(!gl.getProgramParameter(result,gl.LINK_STATUS))throw Error(gl.getProgramInfoLog(result));
    return result;
  }
  const attributes=`
    layout(location=0) in vec3 pos;
    layout(location=1) in vec2 tile;
    layout(location=2) in vec4 light;
    out vec2 uv;
    vec3 projectSun(vec3 p){
      float h=p.y-70.;
      return vec3((p.x-120.+.718*h)/160.,(p.z-88.-.50*h)/122.,-h/220.);
    }`;
  const material='uniform sampler2D blocks; in vec2 uv;';
  const shadow=program(attributes+`
    void main(){ uv=tile; gl_Position=vec4(projectSun(pos),1.); }`,
    material+'void main(){ if(texture(blocks,uv).a<.4)discard; }');
  const camera=`
    uniform vec3 forward,right,up;
    uniform vec2 scale;`;
  const haze='const vec3 horizon=vec3(.86,.91,.92);';
  const sky=program(camera+`
    out vec3 ray;
    void main(){
      vec2 v=vec2(gl_VertexID==1?3.:-1.,gl_VertexID==2?3.:-1.);
      ray=forward+right*v.x/scale.x+up*v.y/scale.y;
      gl_Position=vec4(v,1.,1.);
    }`, haze+`
    in vec3 ray;
    out vec4 color;
    void main(){
      vec3 d=normalize(ray);
      float glow=pow(max(dot(d,normalize(vec3(-.56,.78,.39))),0.),16.);
      vec3 blue=mix(horizon,vec3(.26,.59,.87),smoothstep(-.06,.78,d.y));
      color=vec4(blue+vec3(.65,.51,.32)*glow,1.);
    }`);
  const scene=program(attributes+camera+`
    uniform vec3 eye;
    out vec4 tint;
    out vec3 world,sun;
    void main(){
      uv=tile; tint=light; world=pos;
      vec3 v=pos-eye;
      float d=dot(v,forward);
      gl_Position=vec4(vec2(dot(v,right),dot(v,up))*scale,1.0004*d-.1,d);
      sun=projectSun(pos)*.5+.5;
    }`,material+haze+`
    uniform highp sampler2DShadow depth;
    in vec3 world,sun;
    in vec4 tint;
    out vec4 color;
    void main(){
      vec4 tex=texture(blocks,uv);
      if(tex.a<.4 && tint.w>=0.)discard;
      float light=texture(depth,sun-vec3(0.,0.,.00028))*tint.w;
      vec3 rgb=tex.rgb*tint.rgb*(vec3(.69,.73,.82)+light*vec3(.67,.54,.36));
      if(tint.w<0.)rgb=vec3(1.,.75,.37)*(.6+tex.r*.8);
      float edge=max(smoothstep(85.,119.,abs(world.x-120.)),smoothstep(60.,87.,abs(world.z-88.)));
      float fog=smoothstep(18.,150.,1./gl_FragCoord.w);
      color=vec4(mix(rgb,horizon,max(edge,fog)),1.);
    }`);

  const atlas=gl.createTexture(), sun=gl.createTexture(), fbo=gl.createFramebuffer();
  const image=new Image();
  image.src='data:image/png;base64,__BLOCKS__';
  const ready=image.decode().then(()=>{
    gl.bindTexture(gl.TEXTURE_2D,atlas);
    gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,gl.RGBA,gl.UNSIGNED_BYTE,image);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAG_FILTER,gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.NEAREST_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MAX_LEVEL,3);
    gl.generateMipmap(gl.TEXTURE_2D);
  });
  const size=Math.min(4096,gl.getParameter(gl.MAX_TEXTURE_SIZE));
  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D,sun);
  gl.texStorage2D(gl.TEXTURE_2D,1,gl.DEPTH_COMPONENT24,size,size);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_COMPARE_MODE,gl.COMPARE_REF_TO_TEXTURE);
  gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
  gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.DEPTH_ATTACHMENT,gl.TEXTURE_2D,sun,0);
  gl.drawBuffers([gl.NONE]);
  gl.readBuffer(gl.NONE);
  gl.bindFramebuffer(gl.FRAMEBUFFER,null);
  gl.activeTexture(gl.TEXTURE0);
  gl.bindBuffer(gl.ARRAY_BUFFER,gl.createBuffer());
  for(const [index,n,offset] of [[0,3,0],[1,2,12],[2,4,20]]){
    gl.enableVertexAttribArray(index);
    gl.vertexAttribPointer(index,n,gl.FLOAT,false,36,offset);
  }
  gl.useProgram(scene);
  gl.uniform1i(gl.getUniformLocation(scene,'depth'),1);
  let count;
  function bake(vertices){
    count=vertices.length/9;
    gl.bufferData(gl.ARRAY_BUFFER,vertices,gl.STATIC_DRAW);
    gl.bindFramebuffer(gl.FRAMEBUFFER,fbo);
    gl.viewport(0,0,size,size);
    gl.enable(gl.DEPTH_TEST);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.useProgram(shadow);
    gl.drawArrays(gl.TRIANGLES,0,count);
    gl.bindFramebuffer(gl.FRAMEBUFFER,null);
  }
  function draw(eye,yaw,pitch){
    const w=canvas.width,h=canvas.height;
    gl.viewport(0,0,w,h);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    const s=Math.sin(yaw),c=Math.cos(yaw),v=Math.sin(pitch),u=Math.cos(pitch);
    for(const pass of [sky,scene]){
      gl.useProgram(pass);
      const loc=name=>gl.getUniformLocation(pass,name);
      gl.uniform3f(loc('forward'),s*u,v,-c*u);
      gl.uniform3f(loc('right'),c,0,s);
      gl.uniform3f(loc('up'),-s*v,u,c*v);
      gl.uniform2f(loc('scale'),1.46*h/w,1.46);
      if(pass===sky){
        gl.disable(gl.DEPTH_TEST);
        gl.drawArrays(gl.TRIANGLES,0,3);
      }else{
        gl.enable(gl.DEPTH_TEST);
        gl.uniform3fv(loc('eye'),eye);
        gl.drawArrays(gl.TRIANGLES,0,count);
      }
    }
  }
  return {ready,bake,draw};
}

const flight=(()=>{
  const canvas=$('flight'),viewer=$('viewer'),select=$('destination'),keys=new Set();
  let renderer,ready=false,eye,yaw,pitch,last,frame,floors;
  function reset(){
    keys.clear();ready=false;
    canvas.style.visibility='hidden';
    $('location').hidden=true;
    select.replaceChildren();
    for(const b of $('tour').querySelectorAll('button,select'))b.disabled=true;
  }
  function draw(){
    if(!ready||!active('view3'))return;
    renderer.draw(eye,yaw,pitch);
    const [x,y,z]=eye,site=world.sites[selected].site;
    $('location').textContent='X '+(site.x+Math.floor(x)-ground.width/2)+'　Y '+y.toFixed(1)+'　Z '+(site.z+Math.floor(z)-ground.height/2);
  }
  function resize(){
    const ratio=Math.min(devicePixelRatio,1.75);
    canvas.width=Math.round(canvas.clientWidth*ratio);
    canvas.height=Math.round(canvas.clientHeight*ratio);
    draw();
  }
  new ResizeObserver(resize).observe(canvas);
  const level=([x,z])=>elev(local.tiles[x+z*local.width]);
  function keepAboveGround(){
    const [x,y,z]=eye;
    eye[1]=clamp(y,floors[Math.floor(x)+Math.floor(z)*local.width]+1.35,245);
  }
  function jump(where){
    if(!ready)return;
    const x=ground.width/2+.5,z=ground.height/2+.5;
    const y=level(local.pieces[0]?.door??[x-.5,z-.5]);
    if(where==='aerial'){
      eye=[x-15,y+23,z+22]; yaw=Math.atan2(15,22);pitch=-.61;
    }else if(where==='street'){
      eye=[x-1,y+2.7,z+9]; yaw=.52;pitch=.12;
    }else{
      const p=local.pieces[select.value], [a,b]=p.door,[dx,dz]=p.dir;
      const inside=where==='enter',d=inside?(p.kind==='hut'?0:1): -2.9;
      eye=[a+.5+dx*d,level(p.door)+(inside?2.6:2.9),b+.5+dz*d];
      yaw=Math.atan2(dx,-dz);pitch=inside?-.105:.12;
      if(inside&&p.kind==='smith'){ yaw-=.45;pitch=-.21; }
    }
    keepAboveGround();
    if(active('view3'))canvas.focus({preventScroll:true});
    draw();
  }
  async function load(vertices){
    try{
      renderer??=villageRenderer(canvas);
      const version=seq;
      await renderer.ready;
      if(seq!==version)return;
      floors=Uint8Array.from(local.tiles,elev);
      for(const {kind,rect:[x,z,w,h],door} of local.pieces){
        if(kind==='road')continue;
        for(let j=z;j<z+h;j++){
          const start=x+j*local.width;
          floors.fill(level(door),start,start+w);
        }
      }
      renderer.bake(vertices);
      ready=true;
      canvas.style.visibility='visible';
      $('location').hidden=false;
      $('busy').hidden=true;
      for(const kind of ['hall','cottage','smith','hut','store']){
        let n=0;
        local.pieces.forEach((p,i)=>{
          if(p.kind===kind)select.add(new Option(kinds[kind][0]+' '+(++n),i));
        });
      }
      $('aerial').disabled=false;
      $('street').disabled=!local.pieces.length;
      select.disabled=$('door').disabled=$('enter').disabled=!select.length;
      jump('aerial');
    }catch(e){error(e.message)}
  }
  for(const id of ['aerial','street','enter','door'])$(id).onclick=()=>jump(id);
  select.onchange=()=>jump('door');
  function mode(fly){
    stop();
    viewer.classList.toggle('flying',fly);
    $('view3').setAttribute('aria-pressed',fly);
    $('view2').setAttribute('aria-pressed',!fly);
    keys.clear();
    if(local){
      $('busy').hidden=!fly||ready;
      if(fly){
        $('bare').setAttribute('aria-pressed','false');
        progress.value=progress.max;stop();draw();
      }
      fit();
    }
  }
  $('view3').onclick=()=>mode(true);
  $('view2').onclick=()=>mode(false);
  $('wide').onclick=()=>$('wide').textContent=viewer.classList.toggle('wide')?'退出展开　Esc':'展开视图';

  let pointer;
  canvas.onpointerdown=e=>{
    canvas.setPointerCapture(e.pointerId);
    pointer=e;canvas.focus({preventScroll:true});
  };
  canvas.onlostpointercapture=()=>pointer=null;
  document.addEventListener('pointerlockchange',()=>{pointer=null;keys.clear()});
  canvas.ondblclick=()=>canvas.requestPointerLock?.()?.catch(()=>{});
  function look(dx,dy){
    yaw+=dx*.005;
    pitch=clamp(pitch-dy*.005,-1.55,1.55);
    draw();
  }
  canvas.onpointermove=e=>{
    if(!pointer||document.pointerLockElement)return;
    look(e.clientX-pointer.clientX,e.clientY-pointer.clientY);
    pointer=e;
  };
  canvas.onmousemove=e=>{
    if(document.pointerLockElement===canvas)look(e.movementX,e.movementY);
  };
  const pressed=code=>Number(keys.has(code));
  function tick(time){
    frame=0;
    if(!ready||!keys.size)return;
    const dt=Math.min(.06,(time-last)/1000);
    last=time;
    const f=pressed('KeyW')-pressed('KeyS'),r=pressed('KeyD')-pressed('KeyA');
    const up=pressed('Space')+pressed('KeyE')-pressed('KeyQ');
    const step=dt*(keys.has('ShiftLeft')||keys.has('ShiftRight')?28:6)/Math.max(1,Math.hypot(f,r,up));
    const s=Math.sin(yaw),c=Math.cos(yaw),k=f*Math.cos(pitch);
    eye[0]=clamp(eye[0]+step*(s*k+c*r),3,ground.width-3);
    eye[2]=clamp(eye[2]+step*(s*r-c*k),3,ground.height-3);
    eye[1]+=step*(up+f*Math.sin(pitch));
    keepAboveGround();
    draw(); frame=requestAnimationFrame(tick);
  }
  window.addEventListener('keydown',e=>{
    if(e.code==='Escape'&&!document.pointerLockElement&&viewer.classList.contains('wide'))$('wide').click();
    if(!ready||!active('view3')||e.target.matches('input,select')||e.metaKey||e.altKey||e.ctrlKey)return;
    if(e.code==='KeyR')return jump('aerial');
    if(!/^(Key[WASDQE]|ShiftLeft|ShiftRight|Space)$/.test(e.code))return;
    e.preventDefault();
    keys.add(e.code);
    if(!frame){last=performance.now();frame=requestAnimationFrame(tick)}
  });
  window.addEventListener('keyup',e=>keys.delete(e.code));
  window.addEventListener('blur',()=>keys.clear());
  return {reset,load};
})();
