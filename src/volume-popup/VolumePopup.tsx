import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface VolumeSettings {
  mic_input_gain_db: number;
  monitor_volume_db: number;
  monitor_mode: boolean;
}

const formatDb = (db: number): string => {
  const rounded = Math.round(db * 2) / 2;
  const sign = rounded > 0 ? "+" : "";
  return `${sign}${rounded.toFixed(rounded % 1 === 0 ? 0 : 1)} dB`;
};

const VolumePopup: React.FC = () => {
  const [micGainDb, setMicGainDb] = useState(0);
  const [monitorDb, setMonitorDb] = useState(0);
  const [monitorMode, setMonitorMode] = useState(false);

  const refreshSettings = () => {
    invoke<VolumeSettings>("get_volume_settings")
      .then((s) => {
        setMicGainDb(s.mic_input_gain_db);
        setMonitorDb(s.monitor_volume_db);
        setMonitorMode(s.monitor_mode);
      })
      .catch((err) => {
        console.error("Failed to load volume settings:", err);
      });
  };

  useEffect(() => {
    refreshSettings();
    window.addEventListener("focus", refreshSettings);
    return () => window.removeEventListener("focus", refreshSettings);
  }, []);

  const updateMicGain = (db: number) => {
    setMicGainDb(db);
    invoke<number>("set_mic_input_gain_db", { db }).catch((err) => {
      console.error("Failed to save mic input gain:", err);
    });
  };

  const updateMonitorVolume = (db: number) => {
    setMonitorDb(db);
    invoke<number>("set_monitor_volume_db", { db }).catch((err) => {
      console.error("Failed to save monitor volume:", err);
    });
  };

  const toggleMonitorMode = (enabled: boolean) => {
    setMonitorMode(enabled);
    invoke<boolean>("set_monitor_mode", { enabled })
      .then((actual) => setMonitorMode(actual))
      .catch((err) => {
        console.error("Failed to toggle monitor mode:", err);
      });
  };

  const closePopup = () => {
    invoke("close_volume_popup").catch((err) => {
      console.error("Failed to close volume popup:", err);
    });
  };

  return (
    <div className="volume-card">
      <div className="volume-header" data-tauri-drag-region>
        <span className="volume-title" data-tauri-drag-region>
          Lautstärke
        </span>
        <button
          id="volumeCloseBtn"
          type="button"
          className="volume-close-btn"
          title="Schließen"
          aria-label="Schließen"
          onClick={closePopup}
        >
          ×
        </button>
      </div>

      <div className="volume-control">
        <div className="volume-row">
          <label htmlFor="micGainSlider" className="volume-label">
            Mikrofon-Gain
          </label>
          <div className="volume-meta">
            <span className="volume-value">{formatDb(micGainDb)}</span>
            <button
              id="micGainResetBtn"
              type="button"
              className="volume-reset-btn"
              title="Auf 0 dB zurücksetzen"
              onClick={() => updateMicGain(0)}
            >
              0 dB
            </button>
          </div>
        </div>
        <input
          id="micGainSlider"
          type="range"
          min={0}
          max={24}
          step={0.5}
          value={micGainDb}
          onChange={(e) => updateMicGain(Number(e.target.value))}
          className="volume-slider"
        />
      </div>

      <label htmlFor="monitorModeCheckbox" className="volume-checkbox-row">
        <input
          id="monitorModeCheckbox"
          type="checkbox"
          checked={monitorMode}
          onChange={(e) => toggleMonitorMode(e.target.checked)}
          className="volume-checkbox"
        />
        <span>Monitor Mode</span>
      </label>

      <div className="volume-control">
        <div className="volume-row">
          <label htmlFor="monitorVolumeSlider" className="volume-label">
            Monitor-Lautstärke
          </label>
          <div className="volume-meta">
            <span className="volume-value">{formatDb(monitorDb)}</span>
            <button
              id="monitorVolumeResetBtn"
              type="button"
              className="volume-reset-btn"
              title="Auf 0 dB zurücksetzen"
              onClick={() => updateMonitorVolume(0)}
            >
              0 dB
            </button>
          </div>
        </div>
        <input
          id="monitorVolumeSlider"
          type="range"
          min={-24}
          max={24}
          step={0.5}
          value={monitorDb}
          onChange={(e) => updateMonitorVolume(Number(e.target.value))}
          className="volume-slider"
        />
      </div>
    </div>
  );
};

export default VolumePopup;
