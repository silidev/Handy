import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { commands } from "@/bindings";
import { SettingContainer } from "../ui/SettingContainer";
import { useSettings } from "../../hooks/useSettings";

const DB_MIN = -60;
const DB_MAX = -10;
const METER_MAX = 0;

interface NoiseGateSliderProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

const dbToMeterPercent = (db: number): number =>
  Math.max(0, Math.min(100, ((db - DB_MIN) / (METER_MAX - DB_MIN)) * 100));

export const NoiseGateSlider: React.FC<NoiseGateSliderProps> = ({
  descriptionMode = "tooltip",
  grouped = false,
}) => {
  const { t } = useTranslation();
  const { getSetting, updateSetting } = useSettings();
  const thresholdDb = getSetting("noise_gate_threshold_db") ?? null;
  const selectedMic = getSetting("selected_microphone");
  const selectedChannel = getSetting("selected_channel");

  const [levelDb, setLevelDb] = useState<number>(DB_MIN);
  const [peakDb, setPeakDb] = useState<number>(DB_MIN);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;

    listen<number>("mic-level", (event) => {
      if (!active) return;
      const clamped = Math.max(DB_MIN, Math.min(METER_MAX, event.payload));
      setLevelDb(clamped);
      setPeakDb((prev) => (clamped > prev ? clamped : prev * 0.92 + clamped * 0.08));
    }).then((fn) => {
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });

    commands.startMicLevelMonitor().catch(() => {});

    return () => {
      active = false;
      unlisten?.();
      commands.stopMicLevelMonitor().catch(() => {});
    };
  }, [selectedMic, selectedChannel]);

  const sliderValue = thresholdDb ?? DB_MIN;
  const isEnabled = thresholdDb !== null;
  const levelPercent = dbToMeterPercent(levelDb);
  const peakPercent = dbToMeterPercent(peakDb);
  const thresholdPercent = dbToMeterPercent(sliderValue);
  const passesGate = !isEnabled || levelDb >= thresholdDb;

  const handleSliderChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = Number(e.target.value);
    updateSetting("noise_gate_threshold_db", val <= DB_MIN ? null : val);
  };

  return (
    <SettingContainer
      title={t("settings.sound.noiseGate.title")}
      description={t("settings.sound.noiseGate.description")}
      descriptionMode={descriptionMode}
      grouped={grouped}
      layout="horizontal"
    >
      <div className="flex items-center gap-3 w-full min-w-[200px] max-w-[260px]">
        <div
          className="relative flex-1 h-5 select-none flex items-center"
          title={`${Math.round(levelDb)} dB`}
        >
          {/* Meter track */}
          <div className="relative w-full h-3 rounded-full bg-mid-gray/25 overflow-hidden">
            {/* Live RMS level bar */}
            <div
              className={`absolute inset-y-0 left-0 transition-[width] duration-75 ${
                passesGate ? "bg-emerald-500/80" : "bg-mid-gray/55"
              }`}
              style={{ width: `${levelPercent}%` }}
            />
            {/* Subtle smoothed peak indicator */}
            <div
              className="absolute inset-y-0 w-0.5 bg-white/60 pointer-events-none"
              style={{ left: `calc(${peakPercent}% - 1px)` }}
            />
            {/* Overlaid threshold line */}
            <div
              className={`absolute inset-y-0 w-0.5 pointer-events-none ${
                isEnabled ? "bg-logo-primary" : "bg-mid-gray/60"
              }`}
              style={{ left: `calc(${thresholdPercent}% - 1px)` }}
            />
          </div>
          {/* Visible slider thumb */}
          <div
            className={`absolute top-1/2 -translate-y-1/2 -translate-x-1/2 w-3.5 h-3.5 rounded-full border-2 shadow pointer-events-none transition-colors ${
              isEnabled
                ? "bg-logo-primary border-white"
                : "bg-mid-gray border-white/80"
            }`}
            style={{ left: `${thresholdPercent}%` }}
          />
          {/* Interactive range input spanning the -60..-10 dB portion of the -60..0 dB meter */}
          <input
            type="range"
            min={DB_MIN}
            max={DB_MAX}
            step={1}
            value={sliderValue}
            onChange={handleSliderChange}
            aria-label={t("settings.sound.noiseGate.title")}
            className="absolute inset-y-0 left-0 h-full opacity-0 cursor-ew-resize"
            style={{
              width: `${dbToMeterPercent(DB_MAX)}%`,
            }}
          />
        </div>
        <span className="text-xs font-mono tabular-nums text-mid-gray w-12 text-right shrink-0">
          {isEnabled ? `${Math.round(thresholdDb)} dB` : t("settings.sound.noiseGate.off")}
        </span>
      </div>
    </SettingContainer>
  );
};
