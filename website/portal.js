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

function animate(T) {
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('webgl2', { alpha: true, antialias: true });
  if (!context) return;
  const renderer = new T.WebGLRenderer({ canvas, context, alpha: true });
  const scene = new T.Scene();
  const camera = new T.PerspectiveCamera(2 * Math.atan(220 / 600) * 180 / Math.PI, 660 / 440, 1, 1500);
  camera.position.z = 600;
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
    pos.setXYZ(i, (x - 10) * (1 - z / 600) + 10, (y + 70) * (1 - z / 600) - 70, z);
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
  let raf = 0, last = 0, time = 0, impulse = 1.75, depth = 0, x = 0, y = 0;
  let aimX = 0, aimY = 0, hover = false, visible = true, lost = false;
  function resize() {
    const width = Math.max(2, Math.min(1320, Math.round(art.clientWidth * 660 / 1152 * devicePixelRatio)));
    renderer.setSize(width, Math.round(width * 2 / 3), false);
  }
  function frame(now) {
    raf = requestAnimationFrame(frame);
    if (now - last < 32) return;
    const dt = Math.min(0.065, (now - last) / 1000);
    last = now;
    time += dt;
    impulse = Math.max(0, impulse - dt);
    const approach = impulse > 0 ? Math.min(1, impulse * 1.6) : 0;
    const target = Math.max(approach, hover ? .72 : .26 + .11 * Math.sin(time * 1.55));
    const ease = 1 - Math.exp(-dt * 6);
    depth += (target - depth) * ease;
    x += (aimX - x) * ease;
    y += (aimY - y) * ease;
    head.position.set(-10 + x * 23, 70 - depth * 70 - y * 12, depth * 265);
    head.rotation.set(y * .13, x * .24, -.045 * x);
    sparks.position.set(-10 + x * 10, 65 - depth * 48, depth * 190);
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
    hover = Math.hypot(dx, dy) < .22;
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
