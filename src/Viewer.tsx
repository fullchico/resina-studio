import { useEffect, useRef, type PointerEvent as ReactPointer } from "react";
import * as THREE from "three";
import { TrackballControls } from "three/addons/controls/TrackballControls.js";
import { PLATE, type Loaded, type Point, type V3, type View } from "./api";

/** `hang`: de cabeça para baixo, como a peça fica na impressora. */
export type Aim = { n: number; azimuth: number; elevation: number; hang?: boolean };
type Props = { models: Loaded[]; cut: number; height: number; supports: boolean; xray: boolean; resin: number | null; ghost: boolean; rulers: boolean; point: Point | null; onPick: (p: Point | null) => void; aim: Aim };
type Scene = { renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera; controls: TrackballControls; group: THREE.Group; draw: () => void; side: THREE.Plane; top: THREE.Plane; resin: THREE.Mesh; rulers: THREE.Group; pin: THREE.Mesh };

const AXES = [["X", "#ff6b6b", 1, 0, 0], ["Y", "#6fd36f", 0, 1, 0], ["Z", "#6aa8ff", 0, 0, 1]] as const;

const geometry = new WeakMap<Float32Array, THREE.BufferGeometry>();
function geo(a: Float32Array) {
  let g = geometry.get(a);
  if (!g) {
    g = new THREE.BufferGeometry();
    g.setAttribute("position", new THREE.BufferAttribute(a, 3));
    g.computeBoundingSphere();
    geometry.set(a, g);
  }
  return g;
}

/** Texto sempre de frente para a câmera. */
function label(text: string, color: string, height: number, x: number, y: number, z: number) {
  const c = document.createElement("canvas"), g = c.getContext("2d")!, font = "600 44px sans-serif";
  g.font = font;
  c.width = Math.ceil(g.measureText(text).width) + 8;
  c.height = 56;
  g.font = font;
  g.fillStyle = color;
  g.textBaseline = "middle";
  g.fillText(text, 4, 30);
  const map = new THREE.CanvasTexture(c);
  map.colorSpace = THREE.SRGBColorSpace;
  const s = new THREE.Sprite(new THREE.SpriteMaterial({ map, transparent: true, depthWrite: false }));
  s.scale.set((height * c.width) / c.height, height, 1);
  s.position.set(x, y, z);
  return s;
}

/** Eixos no canto da mesa e régua em mm. O zero de X e Y é o centro, como na CLI. */
function rulerSet() {
  const g = new THREE.Group(), x0 = -PLATE.x / 2, y0 = -PLATE.y / 2, top = 100;
  const line = (color: string, pts: number[]) => g.add(new THREE.LineSegments(new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3)), new THREE.LineBasicMaterial({ color })));
  const [x, y, z] = AXES.map((a) => a[1]);
  const px = [x0, y0, 0, -x0 + 6, y0, 0], py = [x0, y0, 0, x0, -y0 + 6, 0], pz = [x0, y0, 0, x0, y0, top + 6];
  for (let v = -40; v <= 40; v += 20) { px.push(v, y0, 0, v, y0 - 2, 0); g.add(label(String(v), x, 3.6, v, y0 - 5, 0)); }
  for (let v = -60; v <= 60; v += 20) { py.push(x0, v, 0, x0 - 2, v, 0); g.add(label(String(v), y, 3.6, x0 - 6, v, 0)); }
  for (let v = 20; v <= top; v += 20) { pz.push(x0, y0, v, x0 - 2, y0, v); g.add(label(String(v), z, 3.6, x0 - 6, y0, v)); }
  line(x, px); line(y, py); line(z, pz);
  g.add(label("X", x, 6, -x0 + 10, y0, 0), label("Y", y, 6, x0, -y0 + 10, 0), label("Z", z, 6, x0, y0, top + 11));
  return g;
}

/** Número sempre de frente para a câmera e nunca encoberto, para achar os furos. */
function badge(text: string, at: THREE.Vector3, z: number) {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  const x = c.getContext("2d")!;
  x.fillStyle = "#4fc3e8";
  x.beginPath();
  x.arc(32, 32, 30, 0, 7);
  x.fill();
  x.fillStyle = "#10242b";
  x.font = "bold 40px sans-serif";
  x.textAlign = "center";
  x.textBaseline = "middle";
  x.fillText(text, 32, 35);
  const map = new THREE.CanvasTexture(c);
  map.colorSpace = THREE.SRGBColorSpace;
  const s = new THREE.Sprite(new THREE.SpriteMaterial({ map, depthTest: false }));
  s.position.copy(at);
  s.userData.z = z;
  s.scale.setScalar(4.5);
  s.renderOrder = 3;
  return s;
}

/** Distância, em raios da peça, para ela caber na janela. */
function fit(c: THREE.PerspectiveCamera) {
  const half = THREE.MathUtils.degToRad(c.fov / 2);
  return 1 / Math.sin(Math.min(half, Math.atan(Math.tan(half) * c.aspect)));
}

export default function Viewer({ models, cut, height, supports, xray, resin, ghost, rulers, point, onPick, aim }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const ref = useRef<Scene | null>(null);
  const gizmo = useRef<SVGSVGElement>(null);
  const pick = useRef(onPick);
  pick.current = onPick;

  const zoom = (k: number) => {
    const { camera, controls } = ref.current!;
    const d = camera.position.clone().sub(controls.target);
    camera.position.copy(controls.target).add(d.setLength(THREE.MathUtils.clamp(d.length() * k, controls.minDistance, controls.maxDistance)));
    controls.update();
    ref.current!.draw();
  };
  const look = (azimuth: number, elevation: number, hang = false, frame = true) => {
    const s = ref.current!;
    const a = THREE.MathUtils.degToRad(azimuth), e = THREE.MathUtils.degToRad(THREE.MathUtils.clamp(elevation, -89.5, 89.5));
    let far = s.camera.position.distanceTo(s.controls.target);
    if (frame) {
      const box = new THREE.Box3();
      for (const g of s.group.children) for (const c of g.children) if (c.userData.pick) box.expandByObject(c);
      if (box.isEmpty()) return;
      const ball = box.getBoundingSphere(new THREE.Sphere());
      far = ball.radius * fit(s.camera);
      s.controls.target.copy(ball.center);
    }
    s.camera.position.copy(s.controls.target).add(new THREE.Vector3(Math.cos(e) * Math.cos(a), Math.cos(e) * Math.sin(a), (hang ? -1 : 1) * Math.sin(e)).multiplyScalar(far));
    s.camera.up.set(0, 0, hang ? -1 : 1);
    s.controls.update();
    s.draw();
  };
  const drag = useRef<{ x: number; y: number; moved: boolean; axis: string | undefined } | null>(null);
  const axisView = (axis: string) => {
    const [k, sign] = axis.split(",").map(Number);
    if (k === 2) look(-90, 90 * sign, false, false); else look((k === 0 ? 0 : 90) + (sign < 0 ? 180 : 0), 0, false, false);
  };
  const spin = (e: ReactPointer<SVGSVGElement>) => {
    const d = drag.current, s = ref.current!;
    if (!d) return;
    const dx = e.clientX - d.x, dy = e.clientY - d.y;
    if (!d.moved && Math.hypot(dx, dy) < 4) return;
    Object.assign(d, { x: e.clientX, y: e.clientY, moved: true });
    const right = new THREE.Vector3(1, 0, 0).applyQuaternion(s.camera.quaternion), up = new THREE.Vector3(0, 1, 0).applyQuaternion(s.camera.quaternion);
    const q = new THREE.Quaternion().setFromAxisAngle(up, -dx * 0.02).multiply(new THREE.Quaternion().setFromAxisAngle(right, -dy * 0.02));
    s.camera.position.sub(s.controls.target).applyQuaternion(q).add(s.controls.target);
    s.camera.up.copy(up.applyQuaternion(q));
    s.controls.update();
    s.draw();
  };

  useEffect(() => {
    const el = host.current!;
    const renderer = new THREE.WebGLRenderer({ antialias: true });
    renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
    renderer.localClippingEnabled = true;
    el.append(renderer.domElement);
    const scene = new THREE.Scene();
    scene.background = new THREE.Color("#23272b");
    const camera = new THREE.PerspectiveCamera(32, 1, 1, 2000);
    camera.up.set(0, 0, 1);
    camera.position.set(170, -210, 150);
    const light = new THREE.DirectionalLight("#fff", 2.4);
    light.position.set(-0.5, 0.8, 1);
    camera.add(light);
    scene.add(camera, new THREE.HemisphereLight("#eef3f6", "#54504a", 1.5));
    const plate = new THREE.Mesh(new THREE.BoxGeometry(PLATE.x, PLATE.y, 2), new THREE.MeshStandardMaterial({ color: "#3a4045", transparent: true, opacity: 0.55, depthWrite: false }));
    plate.position.z = -1.05;
    const pts: number[] = [];
    for (let x = -40; x <= 40; x += 10) pts.push(x, -PLATE.y / 2, 0, x, PLATE.y / 2, 0);
    for (let y = -60; y <= 60; y += 10) pts.push(-PLATE.x / 2, y, 0, PLATE.x / 2, y, 0);
    const grid = new THREE.LineSegments(new THREE.BufferGeometry().setAttribute("position", new THREE.Float32BufferAttribute(pts, 3)), new THREE.LineBasicMaterial({ color: "#5d666d" }));
    grid.position.z = -0.04;
    const resin = new THREE.Mesh(new THREE.PlaneGeometry(PLATE.x, PLATE.y), new THREE.MeshBasicMaterial({ color: "#e2783a", transparent: true, opacity: 0.28, side: THREE.DoubleSide, depthWrite: false }));
    const group = new THREE.Group();
    const rulers = rulerSet();
    const pin = new THREE.Mesh(new THREE.SphereGeometry(0.7, 20, 14), new THREE.MeshBasicMaterial({ color: "#ffe14d", depthTest: false, transparent: true }));
    pin.renderOrder = 4;
    scene.add(plate, grid, group, resin, rulers, pin);
    const controls = new TrackballControls(camera, renderer.domElement);
    controls.rotateSpeed = 3;
    controls.staticMoving = true;
    controls.target.set(0, 0, 28);
    controls.minDistance = 40;
    controls.maxDistance = 700;
    const turnGizmo = () => {
      const inv = camera.quaternion.clone().invert(), svg = gizmo.current;
      if (!svg) return;
      const ends = [...svg.querySelectorAll<SVGGElement>("[data-axis]")].map((g) => {
        const [k, sign] = g.dataset.axis!.split(",").map(Number);
        const v = new THREE.Vector3().setComponent(k, sign).applyQuaternion(inv).multiplyScalar(36);
        g.querySelector("line")?.setAttribute("x1", String(-v.x));
        g.querySelector("line")?.setAttribute("y1", String(v.y));
        g.setAttribute("transform", `translate(${v.x} ${-v.y})`);
        return { g, z: v.z };
      });
      // Quem está na frente é desenhado por último.
      const order = ends.sort((a, b) => a.z - b.z).map((e) => e.g);
      if (order.some((g, i) => svg.children[i + 1] !== g)) svg.append(...order);
    };
    let queued = false;
    const draw = () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; renderer.render(scene, camera); turnGizmo(); }); } };
    controls.addEventListener("change", draw);
    let alive = true;
    (function tick() { if (alive) { controls.update(); requestAnimationFrame(tick); } })();
    const size = new ResizeObserver(() => {
      if (!el.clientWidth || !el.clientHeight) return;
      renderer.setSize(el.clientWidth, el.clientHeight);
      // A peça continua cabendo quando a janela estreita, no zoom que o usuário deixou.
      const before = fit(camera);
      camera.aspect = el.clientWidth / el.clientHeight;
      camera.updateProjectionMatrix();
      camera.position.sub(controls.target).multiplyScalar(fit(camera) / before).add(controls.target);
      controls.handleResize();
      draw();
    });
    size.observe(el);
    // Clique sem arrastar marca um ponto da peça.
    let down = [0, 0];
    const press = (e: PointerEvent) => { down = [e.clientX, e.clientY]; };
    const release = (e: PointerEvent) => {
      if (e.button !== 0 || Math.hypot(e.clientX - down[0], e.clientY - down[1]) > 4) return;
      const r = renderer.domElement.getBoundingClientRect(), ray = new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, 1 - ((e.clientY - r.top) / r.height) * 2), camera);
      const { side, top } = ref.current!;
      const hit = ray.intersectObjects(group.children.flatMap((g) => g.children.filter((c) => c.userData.pick))).find(({ point: p }) => p.x <= side.constant && p.z <= top.constant);
      pick.current(hit ? { x: hit.point.x, y: hit.point.y, z: hit.point.z, name: hit.object.userData.pick } : null);
    };
    renderer.domElement.addEventListener("pointerdown", press);
    renderer.domElement.addEventListener("pointerup", release);
    // Pinça do trackpad no Safari/WebKit; no Chrome ela já chega como rolagem.
    let pinch = 1;
    const start = (e: Event) => { e.preventDefault(); pinch = 1; };
    const change = (e: Event) => { e.preventDefault(); const k = (e as Event & { scale: number }).scale; zoom(pinch / k); pinch = k; };
    el.addEventListener("gesturestart", start);
    el.addEventListener("gesturechange", change);
    ref.current = { rulers, pin, resin, renderer, scene, camera, controls, group, draw, side: new THREE.Plane(new THREE.Vector3(-1, 0, 0), 1e3), top: new THREE.Plane(new THREE.Vector3(0, 0, -1), 1e3) };
    return () => { alive = false; size.disconnect(); controls.dispose(); renderer.dispose(); renderer.domElement.remove(); };
  }, []);

  useEffect(() => {
    const s = ref.current!;
    const old = new Set<THREE.BufferGeometry>();
    s.group.traverse((o) => { if (o instanceof THREE.Mesh) old.add(o.geometry); if (o instanceof THREE.Sprite) o.material.map?.dispose(); if (o instanceof THREE.Mesh || o instanceof THREE.Sprite) (o.material as THREE.Material).dispose(); });
    s.group.clear();
    const clip = [s.side, s.top];
    for (const m of models) {
      const g = new THREE.Group();
      // O motor entrega o modelo primeiro e os suportes depois.
      geo(m.mesh).setDrawRange(0, supports ? Infinity : m.body * 3);
      const mat = (color: string, side: THREE.Side, opacity = 1) =>
        new THREE.MeshStandardMaterial({ color, side, flatShading: true, roughness: 0.75, clippingPlanes: clip, transparent: opacity < 1, opacity, depthWrite: opacity === 1 });
      g.add(new THREE.Mesh(geo(m.mesh), mat("#b0c5ce", THREE.FrontSide, xray ? 0.16 : 1)));
      // Na simulação, a peça inteira aparece transparente e a parte já impressa, sólida.
      if (ghost) {
        const whole = new THREE.Mesh(geo(m.mesh), new THREE.MeshStandardMaterial({ color: "#b0c5ce", flatShading: true, transparent: true, opacity: 0.16, depthWrite: false }));
        whole.renderOrder = 1;
        g.add(whole);
      }
      if (!xray) g.add(new THREE.Mesh(geo(m.mesh), mat("#e2783a", THREE.BackSide)));
      if (m.cavity) g.add(new THREE.Mesh(geo(m.cavity), mat("#f3ead9", THREE.DoubleSide, xray ? 0.3 : 1)));
      if (xray) for (const p of m.report?.pillars ?? []) {
        const h = p.top - p.base[2];
        const d = new THREE.Mesh(new THREE.CylinderGeometry(p.radius, p.radius, h, 24), mat("#e2783a", THREE.FrontSide));
        d.rotation.x = Math.PI / 2;
        d.position.set(p.base[0], p.base[1], p.base[2] + h / 2);
        g.add(d);
      }
      for (const h of m.report?.holes ?? []) {
        const d = new THREE.Mesh(new THREE.CylinderGeometry(h.radius, h.radius, 0.2, 40), new THREE.MeshBasicMaterial({ color: xray ? "#4fc3e8" : "#14171a", clippingPlanes: clip }));
        const n = new THREE.Vector3(...h.axis);
        d.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), n);
        d.position.set(...h.center).addScaledVector(n, 0.32);
        g.add(d, badge(String((m.report?.holes.indexOf(h) ?? 0) + 1), new THREE.Vector3(...h.center).addScaledVector(n, 1).add(new THREE.Vector3(0, 0, h.radius + 3.5)), h.center[2]));
      }
      for (const i of m.islands ?? []) {
        const d = new THREE.Mesh(new THREE.SphereGeometry(0.9, 16, 12), new THREE.MeshBasicMaterial({ color: "#ff3b5c", depthTest: false, transparent: true }));
        d.position.set(...(i.pos as V3));
        d.userData.z = i.pos[2];
        d.renderOrder = 2;
        g.add(d);
      }
      g.rotation.z = (m.angle * Math.PI) / 180;
      g.position.set(m.x, m.y, 0);
      for (const c of g.children) if (c instanceof THREE.Mesh && (c.geometry === geo(m.mesh) || (m.cavity && c.geometry === geo(m.cavity)))) c.userData.pick = m.name;
      s.group.add(g);
    }
    // Sem isto, as malhas dos projetos anteriores ficam na memória da GPU.
    s.group.traverse((o) => { if (o instanceof THREE.Mesh) old.delete(o.geometry); });
    old.forEach((g) => g.dispose());
    s.draw();
  }, [models, supports, xray, ghost]);

  useEffect(() => {
    const s = ref.current!;
    s.side.constant = cut;
    s.top.constant = height;
    // Marcas não são cortadas pelos planos: some com as que estão acima da altura.
    s.group.traverse((o) => { if (o.userData.z !== undefined) o.visible = o.userData.z <= height; });
    s.resin.visible = resin !== null;
    s.resin.position.z = resin ?? 0;
    s.draw();
  }, [cut, height, resin, models, supports, xray, ghost]);

  const framed = models.map((m) => `${m.id}${m.path}`).join();
  useEffect(() => look(aim.azimuth, aim.elevation, aim.hang), [aim, framed]);

  useEffect(() => {
    const s = ref.current!;
    s.rulers.visible = rulers;
    s.pin.visible = !!point;
    if (point) s.pin.position.set(point.x, point.y, point.z);
    s.draw();
  }, [rulers, point]);

  return (
    <>
      <div className="viewer" ref={host} />
      <div className="compass">
        <svg ref={gizmo} viewBox="-52 -52 104 104" aria-label="Giroscópio: arraste para girar, clique num eixo para alinhar"
          onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); drag.current = { x: e.clientX, y: e.clientY, moved: false, axis: (e.target as Element).closest<SVGGElement>("[data-axis]")?.dataset.axis }; }}
          onPointerMove={spin}
          onPointerUp={() => { const d = drag.current; drag.current = null; if (d && !d.moved && d.axis) axisView(d.axis); }}
          onPointerCancel={() => { drag.current = null; }}>
          <circle r="50" fill="#171a1dcc" stroke="#4b5358" />
          {AXES.flatMap(([n, color], k) => [1, -1].map((sign) => (
            <g key={n + sign} data-axis={`${k},${sign}`} role="button" tabIndex={0} aria-label={`Vista ${sign < 0 ? "menos " : ""}${n}`} onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && axisView(`${k},${sign}`)}>
              {sign > 0 && <line x2="0" y2="0" stroke={color} strokeWidth="3" />}
              <circle r={sign > 0 ? 10 : 7} fill={sign > 0 ? color : "#171a1d"} stroke={color} strokeWidth="1.5" />
              {sign > 0 && <text textAnchor="middle" dy="4.5" fontSize="13" fontWeight="700" fill="#14171a">{n}</text>}
            </g>
          )))}
        </svg>
        <div>
          <button onClick={() => zoom(0.8)} aria-label="Aproximar">+</button>
          <button onClick={() => zoom(1.25)} aria-label="Afastar">−</button>
        </div>
      </div>
    </>
  );
}

export const HOME: Pick<View, "azimuth" | "elevation"> = { azimuth: -51, elevation: 24 };
