import React, { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

interface VolumeSettings {
  mic_input_gain_db: number;
  monitor_volume_db: number;
  monitor_mode: boolean;
}

interface SystemPlaybackDevice {
  id: string;
  name: string;
  is_default: boolean;
}

interface PlaybackDeviceFavorite {
  id: string;
  name: string;
}

interface PlaybackDevicesState {
  devices: SystemPlaybackDevice[];
  active_device_id: string | null;
  favorite_1: PlaybackDeviceFavorite | null;
  favorite_2: PlaybackDeviceFavorite | null;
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

  const [devices, setDevices] = useState<SystemPlaybackDevice[]>([]);
  const [activeDeviceId, setActiveDeviceId] = useState<string | null>(null);
  const [favorite1, setFavorite1] = useState<PlaybackDeviceFavorite | null>(null);
  const [favorite2, setFavorite2] = useState<PlaybackDeviceFavorite | null>(null);
  const [editingFavorites, setEditingFavorites] = useState(false);
  const [playbackError, setPlaybackError] = useState<string | null>(null);

  const refreshPlaybackState = useCallback(() => {
    invoke<PlaybackDevicesState>("get_playback_devices_state")
      .then((state) => {
        setDevices(state.devices);
        setActiveDeviceId(state.active_device_id);
        setFavorite1(state.favorite_1);
        setFavorite2(state.favorite_2);
      })
      .catch((err) => {
        console.error("Failed to load playback devices:", err);
      });
  }, []);

  const refreshSettings = useCallback(() => {
    invoke<VolumeSettings>("get_volume_settings")
      .then((s) => {
        setMicGainDb(s.mic_input_gain_db);
        setMonitorDb(s.monitor_volume_db);
        setMonitorMode(s.monitor_mode);
      })
      .catch((err) => {
        console.error("Failed to load volume settings:", err);
      });
    refreshPlaybackState();
  }, [refreshPlaybackState]);

  useEffect(() => {
    refreshSettings();
    window.addEventListener("focus", refreshSettings);
    return () => window.removeEventListener("focus", refreshSettings);
  }, [refreshSettings]);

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

  const setExpanded = (expanded: boolean) => {
    setEditingFavorites(expanded);
    if (expanded) {
      refreshPlaybackState();
    }
    invoke("set_volume_popup_expanded", { expanded }).catch((err) => {
      console.error("Failed to resize volume popup:", err);
    });
  };

  const closePopup = () => {
    setEditingFavorites(false);
    invoke("close_volume_popup").catch((err) => {
      console.error("Failed to close volume popup:", err);
    });
  };

  const switchPlaybackDevice = (fav: PlaybackDeviceFavorite | null) => {
    if (!fav) return;
    setPlaybackError(null);
    invoke<string>("set_system_playback_device", { deviceId: fav.id })
      .then((id) => {
        setActiveDeviceId(id);
        refreshPlaybackState();
      })
      .catch((err) => {
        const msg = typeof err === "string" ? err : "Gerätewechsel fehlgeschlagen.";
        setPlaybackError(msg);
        console.error("Failed to switch playback device:", err);
      });
  };

  const saveFavorites = (
    next1: PlaybackDeviceFavorite | null,
    next2: PlaybackDeviceFavorite | null,
  ) => {
    setFavorite1(next1);
    setFavorite2(next2);
    invoke("set_playback_favorites", {
      favorite1: next1,
      favorite2: next2,
    }).catch((err) => {
      console.error("Failed to save playback favorites:", err);
    });
  };

  const findFavoriteFromId = (id: string): PlaybackDeviceFavorite | null => {
    if (!id) return null;
    const live = devices.find((d) => d.id === id);
    if (live) return { id: live.id, name: live.name };
    if (favorite1?.id === id) return favorite1;
    if (favorite2?.id === id) return favorite2;
    return null;
  };

  const renderFavoriteButton = (
    id: string,
    fav: PlaybackDeviceFavorite | null,
    fallbackLabel: string,
  ) => {
    const isConnected = fav !== null && devices.some((d) => d.id === fav.id);
    const isActive = fav !== null && fav.id === activeDeviceId;
    const tooltip = fav
      ? isConnected
        ? fav.name
        : `${fav.name} (nicht verbunden)`
      : "Über 'Edit Favorites' festlegen";

    return (
      <button
        id={id}
        type="button"
        className={`playback-fav-btn ${isActive ? "active" : ""}`}
        disabled={!fav || !isConnected}
        title={tooltip}
        onClick={() => switchPlaybackDevice(fav)}
      >
        <span className="playback-fav-btn-text">
          {fav ? fav.name : fallbackLabel}
        </span>
      </button>
    );
  };

  const renderFavoriteSelect = (
    id: string,
    label: string,
    current: PlaybackDeviceFavorite | null,
    onChange: (next: PlaybackDeviceFavorite | null) => void,
  ) => {
    const currentMissing =
      current !== null && !devices.some((d) => d.id === current.id);

    return (
      <div className="playback-edit-row">
        <label htmlFor={id} className="playback-edit-label">
          {label}
        </label>
        <select
          id={id}
          className="playback-select"
          value={current?.id ?? ""}
          onChange={(e) => onChange(findFavoriteFromId(e.target.value))}
        >
          <option value="">— Nicht festgelegt —</option>
          {currentMissing && current && (
            <option value={current.id}>
              {current.name} (nicht verbunden)
            </option>
          )}
          {devices.map((device) => (
            <option key={device.id} value={device.id}>
              {device.name}
            </option>
          ))}
        </select>
      </div>
    );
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

      <div className="playback-section">
        <span className="volume-label">Wiedergabegerät</span>
        <div className="playback-fav-row">
          {renderFavoriteButton("playbackFav1Btn", favorite1, "Favorit 1")}
          {renderFavoriteButton("playbackFav2Btn", favorite2, "Favorit 2")}
          <button
            id="editFavoritesBtn"
            type="button"
            className={`playback-edit-btn ${editingFavorites ? "active" : ""}`}
            title="Favoriten für Wiedergabegeräte festlegen"
            onClick={() => setExpanded(!editingFavorites)}
          >
            Edit Favorites
          </button>
        </div>

        {playbackError && (
          <div className="playback-error" title={playbackError}>
            {playbackError}
          </div>
        )}

        {editingFavorites && (
          <div className="playback-edit-panel">
            {renderFavoriteSelect("playbackFav1Select", "Favorit 1", favorite1, (next) =>
              saveFavorites(next, favorite2),
            )}
            {renderFavoriteSelect("playbackFav2Select", "Favorit 2", favorite2, (next) =>
              saveFavorites(favorite1, next),
            )}
            <div className="playback-edit-actions">
              <button
                id="editFavoritesDoneBtn"
                type="button"
                className="volume-reset-btn"
                title="Bearbeitung schließen"
                onClick={() => setExpanded(false)}
              >
                Fertig
              </button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
};

export default VolumePopup;
