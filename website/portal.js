// Three.js 0.180.0, local ESM subset; see three-LICENSE.txt.
// The original image stays behind the relief, including the temple and halo.
const art = document.querySelector('.hero-art');
const still = matchMedia('(prefers-reduced-motion: reduce)');
const source = art.querySelector('picture img');
let ready = false;

async function enable() {
  if (ready || still.matches || !window.WebGL2RenderingContext) return;
  ready = true;
  try {
    await source.decode();
    const three = await import('./three-r180.js');
    if (still.matches) { ready = false; return; }
    animate(three);
  } catch {
    // Unsupported graphics or a missing module must not hide the original.
    art.classList.remove('depth-on');
  }
}

// Rasterize one strip, not a full-screen canvas of text every frame.
function glyphAtlas(T) {
  const strip = document.createElement('canvas');
  const ramp = ' .:;-=+*x%#@';
  strip.width = 24 * ramp.length;
  strip.height = 32;
  const ctx = strip.getContext('2d');
  ctx.fillStyle = '#fff';
  ctx.font = 'bold 28px monospace';
  ctx.textAlign = 'center';
  for (let i = 0; i < ramp.length; i++) ctx.fillText(ramp[i], i * 24 + 12, 25);
  return new T.CanvasTexture(strip);
}

// Swept, tapered cross sections in the same coordinate system as the engraving.
// Each finger pivots at its own knuckle; the sleeve stays fixed at the shoulder.
function createHand(T, scene, pixelScale) {
  const hand = new T.Group();
  scene.add(hand);
  const ink = new T.ShaderMaterial({
    side: T.DoubleSide,
    uniforms: { glyphs: {value: glyphAtlas(T)}, pixelScale, metal: {value: 0} },
    vertexShader: `
      varying vec3 n, v;
      varying vec2 st;
      void main(){
        vec4 p=modelViewMatrix*vec4(position,1.);
        v=-p.xyz; n=normalMatrix*normal; st=uv;
        gl_Position=projectionMatrix*p;
      }`,
    fragmentShader: `
      uniform sampler2D glyphs;
      uniform float pixelScale, metal;
      varying vec3 n,v;
      varying vec2 st;

      // A stable print screen shared across all joints, even as they bend.
      float speckle(vec2 p) {
        return fract(52.982 * fract(dot(p, vec2(.06711, .005837))));
      }
      float halftone(vec2 p, float value) {
        vec2 screen = mat2(.866, .5, -.5, .866) * p / 3.35;
        float dist = length(fract(screen) - .5);
        float radius = .615 * sqrt(value);
        float aa = .44 / (3.35 * pixelScale);
        return 1. - smoothstep(radius - aa, radius + aa, dist);
      }
      void main(){
        vec3 N=normalize(n), V=normalize(v);
        if(dot(N,V)<0.) N=-N;
        vec2 p = gl_FragCoord.xy / pixelScale;
        vec2 cell = p / vec2(7., 9.);
        float ink = speckle(floor(cell));
        float grain = speckle(floor(gl_FragCoord.xy));
        float rim = pow(1. - clamp(dot(N,V),0.,1.), 2.);
        float key = max(0.,dot(N,normalize(vec3(-.72,.68,.36))));
        float edge = max(0.,dot(N,normalize(vec3(.82,.42,.13))));
        float light = .034 + .53 * key * key + .27 * pow(edge,4.) + .69 * rim;
        float value = clamp(mix(light, .64 + .24 * key, metal) + (ink-.5)*.074, .0, 1.);
        float index = floor(clamp(value * 16. + (ink-.5)*3., 0., 11.));
        vec2 uv = (vec2(index,0.) + fract(cell)) / vec2(12.,1.);
        float glyph = textureGrad(glyphs, uv, vec2(1./84.,0.)/pixelScale, vec2(0.,1./9.)/pixelScale).a;
        float dots = halftone(p, value);
        float hatch = .5 + .5 * sin(2.25*p.y + .8*sin(st.x*31.416));
        float mid = smoothstep(.045,.21,value)*(1.-smoothstep(.55,.92,value));
        float tone = .006 + .105*value + dots*(.55-.39*mid) + 1.05*mid*glyph;
        tone += .23*hatch*value + .15*(grain-.5) + .24*rim;
        tone = mix(tone, .51 + .36*dots + .14*grain, metal);
        gl_FragColor=vec4(vec3(clamp(tone,0.,1.)),1.);
      }`,
  });
  const silver = new T.ShaderMaterial({
    vertexShader: ink.vertexShader, fragmentShader: ink.fragmentShader,
    uniforms: { ...ink.uniforms, metal: {value: 1} },
  });
  const joint = new T.SphereGeometry(1, 20, 14);
  function sweep(parent, rows, thickness=1) {
    const path = new T.CatmullRomCurve3(rows.map(([x,y,z])=>new T.Vector3(x,-y,z)));
    const count = (rows.length-1)*6, sides=32;
    const geometry = new T.PlaneGeometry(1,1,sides,count);
    const pos = geometry.attributes.position;
    const up = new T.Vector3(0,0,1);
    for (let i=0; i<=count; i++) {
      const center=path.getPoint(i/count), tangent=path.getTangent(i/count);
      const right=new T.Vector3().crossVectors(up,tangent).normalize();
      const normal=new T.Vector3().crossVectors(tangent,right);
      const k=Math.min(rows.length-2,Math.floor(i/6));
      const radius=rows[k][3]+(rows[k+1][3]-rows[k][3])*(i/6-k);
      for (let j=0;j<=sides;j++) {
        const angle=2*Math.PI*j/sides;
        const p=center.clone().addScaledVector(right,radius*Math.cos(angle))
          .addScaledVector(normal,thickness*radius*Math.sin(angle));
        pos.setXYZ(i*(sides+1)+j,p.x,p.y,p.z);
      }
    }
    geometry.computeVertexNormals();
    const mesh=new T.Mesh(geometry,ink);
    parent.add(mesh);
    return mesh;
  }
  // Flattened metacarpals and a flared cuff.
  sweep(hand, [[-42,-62,-98,0],[-26,-62,-68,33],[-9,-53,-35,40],
    [0,-22,-10,59],[0,10,0,74],[0,34,6,68],[0,47,7,44],[0,48,6,0]],.49);
  const fingers=[];
  const digits=[[-50,0,-115,29,-142,68,-142,97,17],[-49,35,-74,107,-84,163,-74,196,16],
    [-13,39,-20,117,-17,177,-8,213,17],[22,37,40,108,49,163,46,194,15],[53,28,84,83,94,125,90,149,13]];
  for (const [i,[x,y,a,b,c,d,e,f,r]] of digits.entries()) {
    const pivot=new T.Group();
    pivot.position.set(x,-y,i===0?-5:8);
    hand.add(pivot);
    fingers.push(pivot);
    const u=a-x,w=b-y,m=c-x,l=d-y;
    const tip=e-x, end=f-y;
    sweep(pivot,[[0,-17,-7,0],[0,0,0,r*1.12],[u*.6,w*.6,31,r*.82],
      [u,w,51,r*.95],[u+(m-u)*.12,w+(l-w)*.12,53,r*.78],
      [m,l,61,r*.73],[m+(tip-m)*.24,l+(end-l)*.24,58,r*.62],
      [tip,end,44,r*.43],[tip+1,end+4,39,0]]);
    const knuckle=new T.Mesh(joint,ink);
    knuckle.scale.set(r,r*1.13,r*.9);
    knuckle.position.set(u,-w,51);
    pivot.add(knuckle);
    // Bright wire ferrules at the two distal joints.
    for(const t of [.49,.81]) {
      const band=new T.Mesh(new T.TorusGeometry(r*(t<.5?.97:.72),.75,5,28),silver);
      band.position.set(t<.5?u:m,t<.5?-w:-l,t<.5?51:61);
      band.rotation.set(1.2,0,0);
      band.rotateY(-Math.atan2(m-u,l-w));
      pivot.add(band);
    }
    if(i>0) sweep(hand,[[x*.2-10,-62,-20,0],[x*.6,-16,16,5],[x,y,22,7],[x,y+8,22,0]]);
  }
  // An engraved iris in the back of the hand.
  for(const r of [8,17,20]) {
    const ring=new T.Mesh(new T.TorusGeometry(r,r===8?2:.75,6,48),silver);
    ring.position.set(0,0,42); hand.add(ring);
  }
  const arm=sweep(scene,[[-94,-149,-20,1],[-51,-159,-10,30],[0,-150,0,38],
    [32,-130,15,41],[46,-104,25,36],[52,-80,45,32],[53,-63,50,0]]);
  const vertices=arm.geometry.attributes.position;
  const rest=vertices.array.slice();
  const wrist=new T.Vector3();
  arm.frustumCulled=false;
  return (depth,x,y,time)=>{
    hand.position.set(78-62*depth+17*x,43+12*depth-17*y,25+339*depth);
    hand.rotation.set(-.06+.21*depth+.09*y,.16-.27*depth+.16*x,.32+.09*x);
    wrist.set(-9,53,-35).applyEuler(hand.rotation).add(hand.position);
    // Morph the sleeve toward the wrist while pinning its base to the roof.
    for (let i=0;i<vertices.count;i++) {
      const s=Math.floor(i/33)/36, weight=s*s*(3-2*s);
      vertices.setXYZ(i,rest[i*3]+weight*(wrist.x-53),
        rest[i*3+1]+weight*(wrist.y-63),rest[i*3+2]+weight*(wrist.z-50));
    }
    vertices.needsUpdate=true;
    arm.geometry.computeVertexNormals();
    fingers.forEach((finger,i)=>{
      finger.rotation.x=-.95+1.24*depth+.13*Math.sin(time*1.8+i*.75);
      finger.rotation.z=(i-2)*(.08*depth-.045);
    });
  };
}

function animate(T) {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('webgl2', { alpha: true, antialias: true });
  if (!context) return;
  const renderer = new T.WebGLRenderer({ canvas, context, alpha: true });
  const scene = new T.Scene();
  const camera = new T.PerspectiveCamera(2 * Math.atan(360 / 900) * 180 / Math.PI, 800 / 720, 1, 1500);
  camera.position.z = 900;
  const pixelScale = {value: 1};
  const reach = createHand(T,scene,pixelScale);
  canvas.className = 'relief';
  canvas.setAttribute('aria-hidden', 'true');

  // Cut along the hair and jaw, not the roofline. Coordinates refer to a
  // 420 x 300 crop at x=340 in the original 1152 x 864 engraving.
  const crop = document.createElement('canvas');
  crop.width = 420;
  crop.height = 300;
  const pen = crop.getContext('2d');
  const outline = new Path2D('M98 201 Q100 130 129 85 Q150 46 213 48 Q289 44 300 142 L303 218 L276 230 L247 222 Q221 243 197 221 L173 242 L128 239 Z');
  pen.filter = 'blur(2px)';
  pen.fill(outline);
  pen.filter = 'none';
  pen.globalCompositeOperation = 'source-in';
  pen.drawImage(source, 340, 0, 420, 300, 0, 0, 420, 300);
  const texture = new T.CanvasTexture(crop);
  texture.colorSpace = T.SRGBColorSpace;
  const surface = new T.PlaneGeometry(420, 300, 84, 60);
  const pos = surface.attributes.position;
  for (let i = 0; i < pos.count; i++) {
    const x = pos.getX(i), y = pos.getY(i);
    const z = 42 * Math.exp(-((x - 23) ** 2 / 5900 + (y + 17) ** 2 / 6800));
    // Compensate for perspective so the resting portrait fits its source.
    pos.setXYZ(i, (x - 170) * (1 - z / 900) + 170, (y + 210) * (1 - z / 900) - 210, z);
  }
  const head = new T.Mesh(surface, new T.MeshBasicMaterial({map: texture, transparent: true, depthWrite: false}));
  scene.add(head);
  const dust = new T.BufferGeometry();
  const flecks = [];
  for (let i = 0; i < 112; i++) {
    const a = i * 2.39996, radius = 105 + (i * 37 % 104);
    flecks.push(Math.cos(a) * radius, Math.sin(a) * radius * .75, (i * 53 % 180));
  }
  dust.setAttribute('position', new T.Float32BufferAttribute(flecks, 3));
  const sparks = new T.Points(dust, new T.PointsMaterial({size: 2.2, transparent: true, depthWrite: false}));
  scene.add(sparks);
  art.append(canvas);
  let raf = 0, last = 0, time = 0, impulse = 2.4, depth = 0, x = 0, y = 0;
  let aimX = 0, aimY = 0, hover = false, visible = true, lost = false;
  function resize() {
    const width = Math.max(2, Math.min(1320, Math.round(art.clientWidth * 800 / 1152 * devicePixelRatio)));
    // Keep the spacing physical on small screens without bloating the buffer.
    pixelScale.value = Math.max(.82, Math.min(1.85, width / 760));
    renderer.setSize(width, Math.round(width * .9), false);
  }
  function frame(now) {
    raf = requestAnimationFrame(frame);
    if (now - last < 30) return;
    const dt = Math.min(0.12, (now - last) / 1000);
    last = now;
    time += dt;
    impulse = Math.max(0, impulse - dt);
    const approach = impulse > 0 ? Math.min(1, impulse * 1.6) : 0;
    const target = Math.max(approach, hover ? .83 : .31 + .17 * Math.sin(time * 1.55));
    const ease = 1 - Math.exp(-dt * 6);
    depth += (target - depth) * ease;
    x += (aimX - x) * ease;
    y += (aimY - y) * ease;
    head.position.set(-170 + x * 8 + depth*25, 210 - depth*50 - y*6, depth*126);
    reach(depth,x,y,time);
    head.rotation.set(y * .13, x * .24, -.045 * x);
    sparks.position.set(-60 + x * 12, 80 - depth * 65, depth * 275);
    sparks.rotation.z = time * .045;
    sparks.material.opacity = .08 + depth * .56;
    renderer.render(scene, camera);
  }
  function sync() {
    const active = !still.matches && !lost;
    art.classList.toggle('depth-on', active);
    cancelAnimationFrame(raf);
    if (active && visible && !document.hidden) {
      last = performance.now();
      raf = requestAnimationFrame(frame);
    }
  }
  function emerge() { impulse = 2.1; }
  function reset() { hover = false; aimX = aimY = 0; }
  art.addEventListener('pointermove', event => {
    if (event.pointerType === 'touch') return;
    const box = art.getBoundingClientRect();
    const dx = (event.clientX - box.left) / box.width - .48;
    const dy = (event.clientY - box.top) / box.height - .2;
    hover = Math.hypot(dx - .15, dy - .13) < .28;
    aimX = Math.max(-1, Math.min(1, dx * 4));
    aimY = Math.max(-1, Math.min(1, dy * 4));
  });
  art.addEventListener('pointerleave', reset);
  art.addEventListener('click', emerge);
  canvas.addEventListener('webglcontextlost', event => { event.preventDefault(); lost = true; sync(); });
  canvas.addEventListener('webglcontextrestored', () => { lost = false; sync(); });
  if ('IntersectionObserver' in window) {
    new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; sync(); }).observe(art);
  }
  document.addEventListener('visibilitychange', sync);
  window.addEventListener('resize', resize);
  still.addEventListener('change', sync);
  resize();
  sync();
}
still.addEventListener('change', enable);
enable();