import { useEffect, useMemo, useRef, useState } from "react";
import * as THREE from "three";
import { getAsset3DPreview, getCharacter3DScene } from "../api";
import type { CharacterRenderScene } from "../types";

interface Props {
  equippedBySlot?: Record<string, string>;
  isMale?: boolean;
  previewAsset?: {
    assetPath: string;
    kind: "item" | "creature";
  };
  embedded?: boolean;
  label?: string;
  fallbackTitle?: string;
  fallbackSubtitle?: string;
  portraitUrl?: string | null;
  onPickInstallDir?: () => void;
}

export function Character3DViewer({
  equippedBySlot = {},
  isMale = true,
  previewAsset,
  embedded = false,
  label,
  fallbackTitle,
  fallbackSubtitle,
  portraitUrl,
  onPickInstallDir,
}: Props) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const [sceneData, setSceneData] = useState<CharacterRenderScene | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [webglError, setWebglError] = useState<string | null>(null);
  const [autoRotate, setAutoRotate] = useState(!embedded);
  const autoRotateRef = useRef(!embedded);
  const resetViewRef = useRef<(() => void) | null>(null);
  const nudgeYawRef = useRef<((delta: number) => void) | null>(null);

  useEffect(() => {
    autoRotateRef.current = autoRotate;
  }, [autoRotate]);

  const equipKey = useMemo(
    () =>
      previewAsset
        ? `preview:${previewAsset.kind}:${previewAsset.assetPath}`
        : JSON.stringify(Object.entries(equippedBySlot).sort()),
    [equippedBySlot, previewAsset]
  );

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    setWebglError(null);
    const req = previewAsset
      ? getAsset3DPreview(previewAsset.assetPath, previewAsset.kind)
      : getCharacter3DScene(equippedBySlot, isMale);
    void req
      .then((res) => {
        if (!cancelled) setSceneData(res);
      })
      .catch((e) => {
        if (!cancelled) {
          setSceneData(null);
          setError(String(e));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [equipKey, isMale]);

  const hasRenderableMesh = Boolean(sceneData && sceneData.parts.length > 0);
  const fallbackReason =
    error ??
    webglError ??
    (!loading && sceneData && sceneData.parts.length === 0
      ? "No compatible 3D meshes found in local game archives."
      : null);

  useEffect(() => {
    const mount = containerRef.current;
    if (!mount || !sceneData || sceneData.parts.length === 0) return;

    const minW = embedded ? 180 : 280;
    const minH = embedded ? 260 : 340;
    const width = Math.max(minW, mount.clientWidth);
    const height = Math.max(minH, mount.clientHeight);

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
    } catch (e) {
      setWebglError(`WebGL unavailable: ${String(e)}`);
      return;
    }

    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(width, height);
    renderer.outputColorSpace = THREE.SRGBColorSpace;
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.08;
    mount.innerHTML = "";
    mount.appendChild(renderer.domElement);

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(34, width / height, 0.05, 60);

    scene.add(new THREE.AmbientLight(0xffffff, 0.62));
    scene.add(new THREE.HemisphereLight(0xfff4e4, 0x24344a, 0.68));

    const keyLight = new THREE.DirectionalLight(0xfff1dc, 1.25);
    keyLight.position.set(2.8, 5.0, 4.5);
    scene.add(keyLight);

    const rimLight = new THREE.DirectionalLight(0xa8d4f0, 0.55);
    rimLight.position.set(-3.5, 3.2, -3.5);
    scene.add(rimLight);

    const fillLight = new THREE.DirectionalLight(0xffe0c0, 0.62);
    fillLight.position.set(-2.6, 2.0, 3.6);
    scene.add(fillLight);

    const heroGroup = new THREE.Group();
    const loader = new THREE.TextureLoader();
    const disposables: Array<{ dispose: () => void }> = [];

    for (const part of sceneData.parts) {
      if (part.positions.length === 0 || part.indices.length === 0) continue;
      const geo = new THREE.BufferGeometry();
      geo.setAttribute(
        "position",
        new THREE.Float32BufferAttribute(part.positions, 3)
      );
      if (part.uvs && part.uvs.length === (part.positions.length / 3) * 2) {
        geo.setAttribute("uv", new THREE.Float32BufferAttribute(part.uvs, 2));
      }
      geo.setIndex(part.indices);
      geo.computeVertexNormals();
      disposables.push(geo);

      let mat: THREE.Material;
      if (part.base_texture_url) {
        const map = loader.load(part.base_texture_url);
        map.colorSpace = THREE.SRGBColorSpace;
        map.flipY = false;
        map.wrapS = THREE.RepeatWrapping;
        map.wrapT = THREE.RepeatWrapping;
        disposables.push(map);

        // Lambert avoids plastic Fresnel glare over UE5's baked albedo textures.
        mat = new THREE.MeshLambertMaterial({
          color: 0xffffff,
          map,
          side: THREE.DoubleSide,
        });
      } else {
        mat = new THREE.MeshStandardMaterial({
          color: new THREE.Color(part.color[0], part.color[1], part.color[2]),
          roughness: part.roughness,
          metalness: part.metalness,
          side: THREE.DoubleSide,
        });
      }
      disposables.push(mat);

      const mesh = new THREE.Mesh(geo, mat);
      mesh.position.set(part.offset[0], part.offset[1], part.offset[2]);
      mesh.rotation.set(part.rotation[0], part.rotation[1], part.rotation[2]);
      mesh.scale.set(part.scale[0], part.scale[1], part.scale[2]);
      heroGroup.add(mesh);
    }

    // UE5 character meshes face -Z after coordinate conversion; rotate PI so hero faces camera.
    heroGroup.rotation.y = Math.PI;
    const box = new THREE.Box3().setFromObject(heroGroup);
    const size = box.getSize(new THREE.Vector3());
    const center = box.getCenter(new THREE.Vector3());
    heroGroup.position.set(-center.x, -box.min.y, -center.z);
    scene.add(heroGroup);

    if (!embedded) {
      const pedestalGeo = new THREE.CylinderGeometry(0.75, 0.88, 0.1, 36);
      const pedestalMat = new THREE.MeshStandardMaterial({
        color: 0x1e2c42,
        roughness: 0.78,
        metalness: 0.22,
      });
      const pedestal = new THREE.Mesh(pedestalGeo, pedestalMat);
      pedestal.position.y = -0.05;
      scene.add(pedestal);
      disposables.push(pedestalGeo, pedestalMat);
    }

    const maxDim = Math.max(size.x, size.y, size.z, 0.25);
    const focusY = previewAsset ? size.y * 0.5 : Math.max(0.65, size.y * 0.49);
    const defaultRadius = previewAsset
      ? Math.max(1.1, maxDim * 2.15)
      : embedded
        ? Math.max(2.9, size.y * 2.06)
        : Math.max(3.0, maxDim * 2.08);

    let yaw = embedded ? 0.04 : 0.25;
    let pitch = embedded ? 0.08 : 0.14;
    let radius = defaultRadius;
    let dragging = false;
    let lastX = 0;
    let lastY = 0;

    const updateCamera = () => {
      const clampedPitch = Math.max(-0.55, Math.min(0.85, pitch));
      camera.position.set(
        Math.sin(yaw) * Math.cos(clampedPitch) * radius,
        focusY + Math.sin(clampedPitch) * radius,
        Math.cos(yaw) * Math.cos(clampedPitch) * radius
      );
      camera.lookAt(0, focusY, 0);
    };
    updateCamera();

    resetViewRef.current = () => {
      yaw = embedded ? 0.04 : 0.25;
      pitch = embedded ? 0.08 : 0.14;
      radius = defaultRadius;
      updateCamera();
    };
    nudgeYawRef.current = (delta: number) => {
      yaw += delta;
      updateCamera();
    };

    const dom = renderer.domElement;
    const onPointerDown = (e: PointerEvent) => {
      dragging = true;
      lastX = e.clientX;
      lastY = e.clientY;
      dom.setPointerCapture(e.pointerId);
    };
    const onPointerMove = (e: PointerEvent) => {
      if (!dragging) return;
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      lastX = e.clientX;
      lastY = e.clientY;
      yaw -= dx * 0.01;
      pitch += dy * 0.008;
      updateCamera();
    };
    const onPointerUp = (e: PointerEvent) => {
      dragging = false;
      if (dom.hasPointerCapture(e.pointerId)) {
        dom.releasePointerCapture(e.pointerId);
      }
    };
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      radius = Math.max(
        1.2,
        Math.min(defaultRadius * 2.4, radius + e.deltaY * 0.003)
      );
      updateCamera();
    };

    dom.addEventListener("pointerdown", onPointerDown);
    dom.addEventListener("pointermove", onPointerMove);
    dom.addEventListener("pointerup", onPointerUp);
    dom.addEventListener("wheel", onWheel, { passive: false });

    const ro = new ResizeObserver(() => {
      const w = Math.max(minW, mount.clientWidth);
      const h = Math.max(minH, mount.clientHeight);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    });
    ro.observe(mount);

    let rafId = 0;
    const animate = () => {
      rafId = requestAnimationFrame(animate);
      if (autoRotateRef.current && !dragging) {
        yaw += 0.005;
        updateCamera();
      }
      renderer.render(scene, camera);
    };
    animate();

    return () => {
      cancelAnimationFrame(rafId);
      ro.disconnect();
      dom.removeEventListener("pointerdown", onPointerDown);
      dom.removeEventListener("pointermove", onPointerMove);
      dom.removeEventListener("pointerup", onPointerUp);
      dom.removeEventListener("wheel", onWheel);
      for (const d of disposables) d.dispose();
      renderer.dispose();
    };
  }, [sceneData, embedded]);

  if (fallbackReason && !loading) {
    return (
      <div className={`tq2-3d-wrap tq2-3d-fallback ${embedded ? "embedded" : ""}`}>
        <img
          src={portraitUrl || "/icon.png"}
          alt={fallbackTitle ?? "Hero Portrait"}
          className="tq2-3d-fallback-portrait"
        />
        <div className="tq2-3d-fallback-title">
          {fallbackTitle ?? "Hero"}
        </div>
        {fallbackSubtitle && (
          <div className="tq2-3d-fallback-sub">{fallbackSubtitle}</div>
        )}
        <div className="tq2-3d-fallback-note" title={fallbackReason}>
          3D preview unavailable
        </div>
        {onPickInstallDir && (
          <button
            type="button"
            className="tq2-mini-btn"
            style={{ marginTop: 6 }}
            onClick={onPickInstallDir}
          >
            Select Game Folder…
          </button>
        )}
      </div>
    );
  }

  return (
    <div className={`tq2-3d-wrap ${embedded ? "embedded" : ""}`}>
      <div
        ref={containerRef}
        className="tq2-3d-canvas"
        style={{ visibility: loading || !hasRenderableMesh ? "hidden" : "visible" }}
      />
      {loading && <div className="tq2-3d-overlay">Loading 3D character…</div>}

      {hasRenderableMesh && !loading && (
        <>
          <div className="tq2-3d-top-controls">
            <button
              type="button"
              className="tq2-mini-btn"
              title={autoRotate ? "Pause auto-rotate" : "Enable auto-rotate"}
              onClick={() => setAutoRotate((v) => !v)}
            >
              {autoRotate ? "Pause" : "Spin"}
            </button>
            <button
              type="button"
              className="tq2-mini-btn"
              title="Reset camera angle"
              onClick={() => resetViewRef.current?.()}
            >
              Reset
            </button>
          </div>

          <button
            type="button"
            className="tq2-rotate-arrow left"
            title="Rotate character left"
            onClick={() => nudgeYawRef.current?.(-0.45)}
          >
            ↶
          </button>
          <button
            type="button"
            className="tq2-rotate-arrow right"
            title="Rotate character right"
            onClick={() => nudgeYawRef.current?.(0.45)}
          >
            ↷
          </button>
        </>
      )}

      {!embedded && (
        <div className="tq2-3d-caption">
          <span>{label ?? "Drag to rotate · Scroll to zoom"}</span>
          {sceneData && <span>{sceneData.parts.length} meshes</span>}
        </div>
      )}
    </div>
  );
}
