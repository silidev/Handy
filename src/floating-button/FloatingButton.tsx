import React, { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import "./FloatingButton.css";

const DRAG_THRESHOLD_PX = 4;
const DEFAULT_SIZE = 84;
const DEFAULT_OPACITY = 0.78;

interface FloatingButtonConfig {
  size: number;
  opacity: number;
}

interface DragState {
  pointerId: number;
  startScreenX: number;
  startScreenY: number;
  startWinX: number;
  startWinY: number;
  lastWinX: number;
  lastWinY: number;
  moved: boolean;
  ready: boolean;
}

const FloatingButton: React.FC = () => {
  const { t } = useTranslation();
  const dragRef = useRef<DragState | null>(null);
  const rafRef = useRef<number | null>(null);
  const [size, setSize] = useState<number>(DEFAULT_SIZE);
  const [opacity, setOpacity] = useState<number>(DEFAULT_OPACITY);

  useEffect(() => {
    commands
      .getAppSettings()
      .then((res) => {
        if (res.status !== "ok") return;
        const s = res.data;
        if (typeof s.floating_button_size === "number") {
          setSize(s.floating_button_size);
        }
        if (typeof s.floating_button_opacity === "number") {
          setOpacity(s.floating_button_opacity);
        }
      })
      .catch(() => {});

    const unlistenPromise = listen<FloatingButtonConfig>(
      "floating-button-config-changed",
      (event) => {
        setSize(event.payload.size);
        setOpacity(event.payload.opacity);
      },
    );

    return () => {
      unlistenPromise.then((fn) => fn()).catch(() => {});
    };
  }, []);

  const handlePointerDown = async (e: React.PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const btn = e.currentTarget;
    btn.setPointerCapture(e.pointerId);

    const state: DragState = {
      pointerId: e.pointerId,
      startScreenX: e.screenX,
      startScreenY: e.screenY,
      startWinX: 0,
      startWinY: 0,
      lastWinX: 0,
      lastWinY: 0,
      moved: false,
      ready: false,
    };
    dragRef.current = state;

    try {
      const pos = await commands.getFloatingButtonPosition();
      if (pos && dragRef.current === state) {
        state.startWinX = pos[0];
        state.startWinY = pos[1];
        state.lastWinX = pos[0];
        state.lastWinY = pos[1];
        state.ready = true;
      }
    } catch {
      // Ignore if window position query fails
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLButtonElement>) => {
    const state = dragRef.current;
    if (!state || !state.ready || state.pointerId !== e.pointerId) return;

    const dxCss = e.screenX - state.startScreenX;
    const dyCss = e.screenY - state.startScreenY;
    if (!state.moved && Math.hypot(dxCss, dyCss) <= DRAG_THRESHOLD_PX) {
      return;
    }

    state.moved = true;
    const dpr = window.devicePixelRatio || 1;
    const nextX = Math.round(state.startWinX + dxCss * dpr);
    const nextY = Math.round(state.startWinY + dyCss * dpr);
    state.lastWinX = nextX;
    state.lastWinY = nextY;

    if (rafRef.current === null) {
      rafRef.current = requestAnimationFrame(() => {
        rafRef.current = null;
        if (dragRef.current === state) {
          commands.moveFloatingButton(state.lastWinX, state.lastWinY);
        }
      });
    }
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLButtonElement>) => {
    const state = dragRef.current;
    if (!state || state.pointerId !== e.pointerId) return;
    dragRef.current = null;

    if (rafRef.current !== null) {
      cancelAnimationFrame(rafRef.current);
      rafRef.current = null;
    }

    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }

    if (state.moved) {
      commands.moveFloatingButton(state.lastWinX, state.lastWinY);
      commands.saveFloatingButtonPosition(state.lastWinX, state.lastWinY);
    } else {
      commands.startRecordingFromFloatingButton();
    }
  };

  const handlePointerCancel = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (dragRef.current?.pointerId === e.pointerId) {
      dragRef.current = null;
    }
  };

  const iconSize = Math.round(size * 0.48);

  return (
    <div className="fb-stage">
      <button
        type="button"
        className="fb-btn"
        style={
          {
            width: `${size}px`,
            height: `${size}px`,
            "--fb-opacity": opacity,
          } as React.CSSProperties
        }
        aria-label={t("floatingButton.startRecording")}
        title={t("floatingButton.startRecording")}
        onPointerDown={handlePointerDown}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onPointerCancel={handlePointerCancel}
      >
        <svg
          viewBox="0 0 24 24"
          aria-hidden="true"
          style={{ width: `${iconSize}px`, height: `${iconSize}px` }}
        >
          <path
            d="M12 14a3 3 0 0 0 3-3V6a3 3 0 0 0-6 0v5a3 3 0 0 0 3 3Z"
            fill="currentColor"
          />
          <path
            d="M17 11a5 5 0 0 1-10 0M12 16v4M9 20h6"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
            fill="none"
          />
        </svg>
      </button>
    </div>
  );
};

export default FloatingButton;
