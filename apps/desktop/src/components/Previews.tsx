import { useEffect, useMemo, useRef, useState } from "react";
import { NenIcon, Slider } from "@export2/ui";
import type { AssetInspection } from "../types";
import { CompareSliderIcon } from "./Icons";

export type CanvasBackdrop = "checker" | "light" | "dark";

export function ComparisonSlider({
  beforeSrc,
  afterSrc,
  beforeLabel,
  afterLabel,
  alt,
  backdrop,
}: {
  beforeSrc: string;
  afterSrc: string;
  beforeLabel: string;
  afterLabel: string;
  alt: string;
  backdrop: CanvasBackdrop;
}) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [splitPct, setSplitPct] = useState(50);
  const [snapping, setSnapping] = useState(false);
  const activePointer = useRef<number | null>(null);

  const updateFromClientX = (clientX: number) => {
    const rect = stageRef.current?.getBoundingClientRect();
    if (!rect || rect.width <= 0) return;
    const raw = ((clientX - rect.left) / rect.width) * 100;
    setSplitPct(Math.max(4, Math.min(96, raw)));
  };

  return (
    <div
      ref={stageRef}
      className={`compare-stage backdrop-${backdrop}`}
      role="slider"
      tabIndex={0}
      aria-label="Before and after comparison slider. Double-click to reset to 50%."
      aria-valuemin={4}
      aria-valuemax={96}
      aria-valuenow={Math.round(splitPct)}
      onDoubleClick={() => {
        setSnapping(true);
        setSplitPct(50);
        window.setTimeout(() => setSnapping(false), 240);
      }}
      onPointerDown={(e) => {
        if (activePointer.current !== null) return;
        setSnapping(false);
        activePointer.current = e.pointerId;
        e.currentTarget.setPointerCapture(e.pointerId);
        updateFromClientX(e.clientX);
      }}
      onPointerMove={(e) => {
        if (activePointer.current !== e.pointerId) return;
        updateFromClientX(e.clientX);
      }}
      onPointerUp={(e) => {
        if (activePointer.current === e.pointerId) activePointer.current = null;
      }}
      onPointerCancel={(e) => {
        if (activePointer.current === e.pointerId) activePointer.current = null;
      }}
      onKeyDown={(e) => {
        if (e.key === "ArrowLeft") {
          setSnapping(false);
          setSplitPct((p) => Math.max(4, p - 4));
        }
        if (e.key === "ArrowRight") {
          setSnapping(false);
          setSplitPct((p) => Math.min(96, p + 4));
        }
      }}
    >
      <div className="compare-layer">
        <img src={afterSrc} alt={`Processed ${alt}`} />
      </div>
      <div
        className={`compare-layer ${snapping ? "snapping" : ""}`}
        style={{ clipPath: `inset(0 ${(100 - splitPct).toFixed(2)}% 0 0)` }}
      >
        <img src={beforeSrc} alt={`Original ${alt}`} />
      </div>
      <div
        className={`compare-divider ${snapping ? "snapping" : ""}`}
        style={{ left: `${splitPct}%` }}
      >
        <div className="compare-handle">
          <CompareSliderIcon size={14} />
        </div>
      </div>
      <span className="compare-badge left num">{beforeLabel}</span>
      <span className="compare-badge right num">{afterLabel}</span>
    </div>
  );
}

/**
 * Interactive frame-scrubbable Lottie visual stage with Play/Pause transport,
 * frame scrubber Slider, and live color/layer visibility reflection.
 */
export function LottieVisualStage({
  inspection,
  backdrop,
}: {
  inspection: AssetInspection;
  backdrop: CanvasBackdrop;
}) {
  const totalFrames = Math.max(1, inspection.animation?.frames ?? 1);
  const fps = Math.max(1, inspection.animation?.fps ?? 60);
  const canAnimate = totalFrames > 1;
  const [playing, setPlaying] = useState(true);
  const [frame, setFrame] = useState(0);

  useEffect(() => {
    if (!canAnimate) {
      setFrame(0);
      return;
    }
    if (!playing) return;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      setFrame((f) => (f + dt * fps) % totalFrames);
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [canAnimate, playing, fps, totalFrames]);

  const progress = canAnimate ? frame / totalFrames : 0;
  const coreScale = 0.88 + 0.2 * (0.5 + 0.5 * Math.sin(progress * Math.PI * 2));
  const ringDeg = progress * 360;

  const primary = inspection.colors[0] ?? "#e11d48";
  const secondary = inspection.colors[1] ?? primary;
  const hasWatermark = inspection.layers.some(
    (l) => l.visible && /watermark/i.test(l.name),
  );
  const hasVisibleArt = inspection.layers.some(
    (l) => l.visible && !/watermark/i.test(l.name),
  );

  return (
    <div className={`visual-mini-stage backdrop-${backdrop}`}>
      <svg
        width="176"
        height="164"
        viewBox="0 0 180 180"
        aria-label="Lottie live preview"
      >
        {hasVisibleArt ? (
          <>
            <circle
              cx="90"
              cy="90"
              r={54 + 5 * Math.sin(progress * Math.PI * 2)}
              fill="none"
              stroke={secondary}
              strokeWidth="4"
              strokeOpacity="0.42"
            />
            <g transform={`rotate(${ringDeg.toFixed(1)} 90 90)`}>
              <circle
                cx="90"
                cy="90"
                r="42"
                fill="none"
                stroke={secondary}
                strokeWidth="5"
                strokeDasharray="18 10"
              />
            </g>
            <g transform={`translate(90 90) scale(${coreScale.toFixed(3)}) translate(-90 -90)`}>
              <circle cx="90" cy="90" r="24" fill={primary} />
            </g>
          </>
        ) : (
          <text
            x="90"
            y="94"
            textAnchor="middle"
            fontSize="11"
            fill="var(--ink-muted)"
          >
            All layers stripped
          </text>
        )}
        {hasWatermark && (
          <g opacity="0.72">
            <rect
              x="28"
              y="76"
              width="124"
              height="28"
              rx="5"
              fill="var(--bg-surface)"
              stroke="var(--border-strong)"
            />
            <text
              x="90"
              y="94"
              textAnchor="middle"
              fontSize="10"
              fontWeight="600"
              letterSpacing="0.08em"
              fill="var(--ink-muted)"
            >
              WATERMARK
            </text>
          </g>
        )}
      </svg>

      <div className="stage-transport">
        {canAnimate && (
          <button
            type="button"
            className="e2-btn e2-btn--icon"
            aria-label={playing ? "Pause animation" : "Play animation"}
            onClick={() => setPlaying((p) => !p)}
          >
            <NenIcon name={playing ? "pause" : "play"} size={13} />
          </button>
        )}
        {canAnimate ? (
          <Slider
            ariaLabel="Scrub animation frame"
            min={0}
            max={totalFrames - 1}
            step={1}
            value={Math.round(frame)}
            onChange={(next) => {
              setPlaying(false);
              setFrame(next);
            }}
          />
        ) : (
          <span className="visual-mini-caption">Static (frame 0)</span>
        )}
        <span className="num mono stage-transport-readout">
          {canAnimate ? `${Math.round(frame)}/${totalFrames}f` : "1f"}
        </span>
      </div>
    </div>
  );
}

type Vec3 = [number, number, number];
type Tri = [Vec3, Vec3, Vec3];

function parseGlbTriangles(bytesBase64?: string): Tri[] | null {
  if (!bytesBase64) return null;
  try {
    const raw = atob(bytesBase64);
    const bytes = Uint8Array.from(raw, (c) => c.charCodeAt(0));
    if (bytes.length < 28 || raw.slice(0, 4) !== "glTF") return null;
    const view = new DataView(bytes.buffer);
    const jsonLen = view.getUint32(12, true);
    const gltf = JSON.parse(new TextDecoder().decode(bytes.slice(20, 20 + jsonLen)));
    const binHeaderOff = 20 + jsonLen;
    if (binHeaderOff + 8 > bytes.length) return null;
    const binLen = view.getUint32(binHeaderOff, true);
    const binStart = binHeaderOff + 8;
    const bin = bytes.slice(binStart, binStart + binLen);
    const binView = new DataView(bin.buffer, bin.byteOffset, bin.byteLength);

    const accessors = gltf.accessors ?? [];
    const bufferViews = gltf.bufferViews ?? [];
    const tris: Tri[] = [];

    for (const mesh of gltf.meshes ?? []) {
      for (const prim of mesh.primitives ?? []) {
        const posIdx = prim.attributes?.POSITION;
        if (posIdx == null) continue;
        const posAcc = accessors[posIdx];
        const posBv = bufferViews[posAcc?.bufferView];
        if (!posAcc || !posBv) continue;
        const count = posAcc.count ?? 0;
        const baseOff = (posBv.byteOffset ?? 0) + (posAcc.byteOffset ?? 0);
        const stride = Math.max(12, posBv.byteStride ?? 12);
        const verts: Vec3[] = [];
        for (let i = 0; i < count; i += 1) {
          const o = baseOff + i * stride;
          if (o + 12 > bin.byteLength) break;
          verts.push([
            binView.getFloat32(o, true),
            binView.getFloat32(o + 4, true),
            binView.getFloat32(o + 8, true),
          ]);
        }
        if (prim.indices != null) {
          const iAcc = accessors[prim.indices];
          const iBv = bufferViews[iAcc?.bufferView];
          if (!iAcc || !iBv) continue;
          const iOff = (iBv.byteOffset ?? 0) + (iAcc.byteOffset ?? 0);
          const idxs: number[] = [];
          for (let i = 0; i < (iAcc.count ?? 0); i += 1) {
            if (iAcc.componentType === 5123 && iOff + i * 2 + 2 <= bin.byteLength) {
              idxs.push(binView.getUint16(iOff + i * 2, true));
            } else if (iAcc.componentType === 5125 && iOff + i * 4 + 4 <= bin.byteLength) {
              idxs.push(binView.getUint32(iOff + i * 4, true));
            } else if (iAcc.componentType === 5121 && iOff + i < bin.byteLength) {
              idxs.push(bin[iOff + i]);
            }
          }
          for (let i = 0; i + 2 < idxs.length; i += 3) {
            const a = verts[idxs[i]];
            const b = verts[idxs[i + 1]];
            const c = verts[idxs[i + 2]];
            if (a && b && c) tris.push([a, b, c]);
          }
        } else {
          for (let i = 0; i + 2 < verts.length; i += 3) {
            tris.push([verts[i], verts[i + 1], verts[i + 2]]);
          }
        }
      }
    }
    if (tris.length === 0) return null;

    // Center & normalize bounding sphere so any uploaded GLB fits the viewport cleanly
    let minX = Infinity, minY = Infinity, minZ = Infinity;
    let maxX = -Infinity, maxY = -Infinity, maxZ = -Infinity;
    for (const tri of tris) {
      for (const [x, y, z] of tri) {
        if (x < minX) minX = x;
        if (y < minY) minY = y;
        if (z < minZ) minZ = z;
        if (x > maxX) maxX = x;
        if (y > maxY) maxY = y;
        if (z > maxZ) maxZ = z;
      }
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    const cz = (minZ + maxZ) / 2;
    const span = Math.max(maxX - minX, maxY - minY, maxZ - minZ, 0.001) / 2;
    return tris.slice(0, 2400).map((tri) =>
      tri.map(([x, y, z]) => [(x - cx) / span, -(y - cy) / span, (z - cz) / span] as Vec3) as Tri,
    );
  } catch {
    return null;
  }
}

function hexToRgbTuple(hex: string): [number, number, number] {
  const c = hex.replace(/^#/, "");
  if (c.length === 6) {
    const n = Number.parseInt(c, 16);
    if (!Number.isNaN(n)) return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  return [225, 29, 72];
}

const FALLBACK_CRYSTAL: Tri[] = [
  [[0, -1, 0], [0, 0, 0.85], [0.85, 0, 0]],
  [[0, -1, 0], [-0.85, 0, 0], [0, 0, 0.85]],
  [[0, -1, 0], [0, 0, -0.85], [-0.85, 0, 0]],
  [[0, -1, 0], [0.85, 0, 0], [0, 0, -0.85]],
  [[0, 1, 0], [0.85, 0, 0], [0, 0, 0.85]],
  [[0, 1, 0], [0, 0, 0.85], [-0.85, 0, 0]],
  [[0, 1, 0], [-0.85, 0, 0], [0, 0, -0.85]],
  [[0, 1, 0], [0, 0, -0.85], [0.85, 0, 0]],
];

/**
 * Interactive HiDPI 3D GLB mesh viewport with real binary geometry parsing,
 * Lambert directional shading, Solid / Wireframe shading toggle, and orbit controls.
 */
export function Model3dVisualStage({
  inspection,
  bytesBase64,
  scaleFactor = 1,
  backdrop,
}: {
  inspection: AssetInspection;
  bytesBase64?: string;
  scaleFactor?: number;
  backdrop: CanvasBackdrop;
}) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [rot, setRot] = useState({ yaw: 0.65, pitch: 0.36 });
  const [wireframe, setWireframe] = useState(false);
  const dragRef = useRef<{ id: number; x: number; y: number } | null>(null);
  const animated = (inspection.scene3d?.animation_count ?? 0) > 0;

  const meshTris = useMemo(
    () => parseGlbTriangles(bytesBase64) ?? FALLBACK_CRYSTAL,
    [bytesBase64],
  );

  useEffect(() => {
    if (!animated) return;
    let raf = 0;
    let last = performance.now();
    const tick = (now: number) => {
      const dt = (now - last) / 1000;
      last = now;
      if (!dragRef.current) {
        setRot((r) => ({ ...r, yaw: r.yaw + dt * 0.65 }));
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [animated]);

  const baseColor = inspection.scene3d?.materials[0]?.base_color ?? "#e11d48";
  const hasHelper =
    inspection.scene3d?.nodes.some((n) => /helper|rig|camera|light/i.test(n)) ?? false;
  const clampedScale = Math.max(0.45, Math.min(1.45, scaleFactor));

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const w = 220;
    const h = 168;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (canvas.width !== w * dpr || canvas.height !== h * dpr) {
      canvas.width = w * dpr;
      canvas.height = h * dpr;
    }
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, w, h);

    const cy = Math.cos(rot.yaw);
    const sy = Math.sin(rot.yaw);
    const cp = Math.cos(rot.pitch);
    const sp = Math.sin(rot.pitch);

    const xform = ([x, y, z]: Vec3): Vec3 => {
      const sx = x * clampedScale;
      const syv = y * clampedScale;
      const sz = z * clampedScale;
      const rx = sx * cy - sz * sy;
      const rz1 = sx * sy + sz * cy;
      const ry = syv * cp - rz1 * sp;
      const rz = syv * sp + rz1 * cp;
      return [rx, ry, rz];
    };

    const proj = ([rx, ry, rz]: Vec3): [number, number, number] => {
      const persp = 2.7 / (3.3 - rz);
      return [w / 2 + rx * 52 * persp, h / 2 + ry * 52 * persp, rz];
    };

    if (hasHelper) {
      const o = proj(xform([0, 0.7, 0]));
      const ax = proj(xform([1.1, 0.7, 0]));
      const ay = proj(xform([0, -1.1, 0]));
      const az = proj(xform([0, 0.7, 1.1]));
      ctx.save();
      ctx.lineWidth = 1.25;
      ctx.setLineDash([3, 3]);
      for (const [end, color] of [
        [ax, "#ef4444"],
        [ay, "#22c55e"],
        [az, "#3b82f6"],
      ] as const) {
        ctx.strokeStyle = color;
        ctx.beginPath();
        ctx.moveTo(o[0], o[1]);
        ctx.lineTo(end[0], end[1]);
        ctx.stroke();
      }
      ctx.restore();
    }

    const [br, bg, bb] = hexToRgbTuple(baseColor);
    const lightDir: Vec3 = [0.45, -0.68, 0.58];
    const renderTris = meshTris
      .map((tri) => {
        const a = xform(tri[0]);
        const b = xform(tri[1]);
        const c = xform(tri[2]);
        const ux = b[0] - a[0], uy = b[1] - a[1], uz = b[2] - a[2];
        const vx = c[0] - a[0], vy = c[1] - a[1], vz = c[2] - a[2];
        const nx = uy * vz - uz * vy;
        const ny = uz * vx - ux * vz;
        const nz = ux * vy - uy * vx;
        const len = Math.hypot(nx, ny, nz) || 1;
        const ndl = Math.abs((nx / len) * lightDir[0] + (ny / len) * lightDir[1] + (nz / len) * lightDir[2]);
        const shade = 0.34 + 0.66 * ndl;
        const pa = proj(a);
        const pb = proj(b);
        const pc = proj(c);
        return { pa, pb, pc, depth: (a[2] + b[2] + c[2]) / 3, shade };
      })
      .sort((a, b) => a.depth - b.depth);

    ctx.lineJoin = "round";
    for (const f of renderTris) {
      ctx.beginPath();
      ctx.moveTo(f.pa[0], f.pa[1]);
      ctx.lineTo(f.pb[0], f.pb[1]);
      ctx.lineTo(f.pc[0], f.pc[1]);
      ctx.closePath();
      if (!wireframe) {
        ctx.fillStyle = `rgb(${Math.round(br * f.shade)}, ${Math.round(bg * f.shade)}, ${Math.round(bb * f.shade)})`;
        ctx.fill();
        ctx.strokeStyle = "rgba(22, 22, 20, 0.28)";
        ctx.lineWidth = 0.85;
        ctx.stroke();
      } else {
        ctx.strokeStyle = baseColor;
        ctx.lineWidth = 1.25;
        ctx.stroke();
      }
    }
  }, [meshTris, rot, clampedScale, baseColor, hasHelper, wireframe]);

  return (
    <div
      className={`visual-mini-stage orbit-stage backdrop-${backdrop}`}
      onPointerDown={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        dragRef.current = { id: e.pointerId, x: e.clientX, y: e.clientY };
        e.currentTarget.setPointerCapture(e.pointerId);
      }}
      onPointerMove={(e) => {
        if (!dragRef.current || dragRef.current.id !== e.pointerId) return;
        const dx = e.clientX - dragRef.current.x;
        const dy = e.clientY - dragRef.current.y;
        dragRef.current = { id: e.pointerId, x: e.clientX, y: e.clientY };
        setRot((r) => ({
          yaw: r.yaw + dx * 0.015,
          pitch: Math.max(-1.2, Math.min(1.2, r.pitch + dy * 0.015)),
        }));
      }}
      onPointerUp={(e) => {
        if (dragRef.current?.id === e.pointerId) dragRef.current = null;
      }}
      onPointerCancel={() => {
        dragRef.current = null;
      }}
    >
      <canvas
        ref={canvasRef}
        style={{ width: 220, height: 168, display: "block" }}
        aria-label="3D PBR mesh preview"
      />
      <div className="stage-transport">
        <div className="mini-toggle" role="group" aria-label="3D shading mode">
          <button
            type="button"
            className={!wireframe ? "active" : ""}
            onClick={() => setWireframe(false)}
          >
            <NenIcon name="solid" size={12} />
            Solid
          </button>
          <button
            type="button"
            className={wireframe ? "active" : ""}
            onClick={() => setWireframe(true)}
          >
            <NenIcon name="wireframe" size={12} />
            Wire
          </button>
        </div>
        <span className="visual-mini-caption num">
          {meshTris.length} tris · {animated ? "Spin" : "Static"}
          {hasHelper ? " · Rig" : ""}
        </span>
      </div>
    </div>
  );
}
