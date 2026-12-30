import { useEffect, useRef } from "react";
import * as THREE from "three";
import { TrackballControls } from "three/addons/controls/TrackballControls.js";
import { PLATE, type Loaded, type V3, type View } from "./api";

/** `hang`: de cabeça para baixo, como a peça fica na impressora. */
export type Aim = { n: number; azimuth: number; elevation: number; hang?: boolean };
type Props = { models: Loaded[]; cut: number; height: number; supports: boolean; xray: boolean; resin: number | null; ghost: boolean; aim: Aim };
type Scene = { renderer: THREE.WebGLRenderer; scene: THREE.Scene; camera: THREE.PerspectiveCamera; controls: TrackballControls; group: THREE.Group; draw: () => void; side: THREE.Plane; top: THREE.Plane; resin: THREE.Mesh };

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

export default function Viewer({ models, cut, height, supports, xray, resin, ghost, aim }: Props) {
  const host = useRef<HTMLDivElement>(null);
  const ref = useRef<Scene | null>(null);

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
    scene.add(plate, grid, group, resin);
    const controls = new TrackballControls(camera, renderer.domElement);
    controls.rotateSpeed = 3;
    controls.staticMoving = true;
    controls.target.set(0, 0, 28);
    controls.minDistance = 40;
    controls.maxDistance = 700;
    let queued = false;
    const draw = () => { if (!queued) { queued = true; requestAnimationFrame(() => { queued = false; renderer.render(scene, camera); }); } };
    controls.addEventListener("change", draw);
    let alive = true;
    (function tick() { if (alive) { controls.update(); requestAnimationFrame(tick); } })();
    const size = new ResizeObserver(() => {
      renderer.setSize(el.clientWidth, el.clientHeight);
      camera.aspect = el.clientWidth / Math.max(1, el.clientHeight);
      camera.updateProjectionMatrix();
      controls.handleResize();
      draw();
    });
    size.observe(el);
    ref.current = { resin, renderer, scene, camera, controls, group, draw, side: new THREE.Plane(new THREE.Vector3(-1, 0, 0), 1e3), top: new THREE.Plane(new THREE.Vector3(0, 0, -1), 1e3) };
    return () => { alive = false; size.disconnect(); controls.dispose(); renderer.dispose(); renderer.domElement.remove(); };
  }, []);

  useEffect(() => {
    const s = ref.current!;
    s.group.traverse((o) => { if (o instanceof THREE.Sprite) o.material.map?.dispose(); if (o instanceof THREE.Mesh || o instanceof THREE.Sprite) (o.material as THREE.Material).dispose(); });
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
      s.group.add(g);
    }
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
  useEffect(() => {
    const s = ref.current!;
    const box = new THREE.Box3().setFromObject(s.group);
    if (box.isEmpty()) return;
    const ball = box.getBoundingSphere(new THREE.Sphere());
    const a = THREE.MathUtils.degToRad(aim.azimuth), e = THREE.MathUtils.degToRad(THREE.MathUtils.clamp(aim.elevation, -89.5, 89.5));
    const half = THREE.MathUtils.degToRad(s.camera.fov / 2);
    const far = ball.radius / Math.sin(Math.min(half, Math.atan(Math.tan(half) * s.camera.aspect)));
    s.controls.target.copy(ball.center);
    s.camera.position.copy(ball.center).add(new THREE.Vector3(Math.cos(e) * Math.cos(a), Math.cos(e) * Math.sin(a), (aim.hang ? -1 : 1) * Math.sin(e)).multiplyScalar(far));
    s.camera.up.set(0, 0, aim.hang ? -1 : 1);
    s.controls.update();
    s.draw();
  }, [aim, framed]);

  return <div className="viewer" ref={host} />;
}

export const HOME: Pick<View, "azimuth" | "elevation"> = { azimuth: -51, elevation: 24 };
