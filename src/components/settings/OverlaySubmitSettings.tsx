import React, { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { useTranslation } from "react-i18next";
import { DikDeleteIcon } from "../icons/DikIcons";
import { Dropdown } from "../ui/Dropdown";
import { SettingContainer } from "../ui/SettingContainer";
import { useSettings } from "../../hooks/useSettings";
import type { OverlaySubmitAppRule, OverlaySubmitKey } from "@/bindings";

interface OverlaySubmitSettingsProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const OverlaySubmitSettings: React.FC<OverlaySubmitSettingsProps> =
  React.memo(({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, refreshSettings, isUpdating } =
      useSettings();
    const [newPattern, setNewPattern] = useState("");
    const [newKey, setNewKey] = useState<OverlaySubmitKey>("enter");

    useEffect(() => {
      let unlisten: (() => void) | undefined;
      listen("overlay-submit-config-changed", () => {
        refreshSettings().catch(() => {});
      }).then((fn) => {
        unlisten = fn;
      });
      return () => unlisten?.();
    }, [refreshSettings]);

    const defaultKey = (getSetting("overlay_submit_default_key") ||
      "ctrl_enter") as OverlaySubmitKey;
    const rules = (getSetting("overlay_submit_app_rules") ??
      []) as OverlaySubmitAppRule[];

    const keyOptions = [
      {
        value: "ctrl_enter",
        label: t("settings.advanced.overlaySubmit.options.ctrlEnter"),
      },
      {
        value: "enter",
        label: t("settings.advanced.overlaySubmit.options.enter"),
      },
      {
        value: "shift_enter",
        label: t("settings.advanced.overlaySubmit.options.shiftEnter"),
      },
      {
        value: "alt_enter",
        label: t("settings.advanced.overlaySubmit.options.altEnter"),
      },
    ];

    const handleAddRule = async (e: React.FormEvent) => {
      e.preventDefault();
      const trimmed = newPattern.trim();
      if (!trimmed) return;
      const needle = trimmed.toLowerCase();
      const next: OverlaySubmitAppRule[] = [
        { pattern: trimmed, key: newKey },
        ...rules.filter((r) => r.pattern.trim().toLowerCase() !== needle),
      ];
      setNewPattern("");
      await updateSetting("overlay_submit_app_rules", next);
    };

    const handleUpdateRuleKey = async (idx: number, key: OverlaySubmitKey) => {
      const next = rules.map((r, i) => (i === idx ? { ...r, key } : r));
      await updateSetting("overlay_submit_app_rules", next);
    };

    const handleRemoveRule = async (idx: number) => {
      const next = rules.filter((_, i) => i !== idx);
      await updateSetting("overlay_submit_app_rules", next);
    };

    return (
      <>
        <SettingContainer
          title={t("settings.advanced.overlaySubmit.title")}
          description={t("settings.advanced.overlaySubmit.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        >
          <Dropdown
            options={keyOptions}
            selectedValue={defaultKey}
            onSelect={(val) =>
              updateSetting(
                "overlay_submit_default_key",
                val as OverlaySubmitKey,
              )
            }
            disabled={isUpdating("overlay_submit_default_key")}
          />
        </SettingContainer>

        <SettingContainer
          title={t("settings.advanced.overlaySubmit.appRules")}
          description={t("settings.advanced.overlaySubmit.appRulesDescription")}
          descriptionMode={descriptionMode}
          grouped={grouped}
          layout="stacked"
        >
          <div className="space-y-2 w-full">
            <form onSubmit={handleAddRule} className="flex items-center gap-2">
              <input
                type="text"
                value={newPattern}
                onChange={(e) => setNewPattern(e.target.value)}
                placeholder={t(
                  "settings.advanced.overlaySubmit.patternPlaceholder",
                )}
                className="flex-1 min-w-0 px-2.5 py-1.5 text-sm rounded-md border border-mid-gray/30 bg-background text-text"
              />
              <Dropdown
                options={keyOptions}
                selectedValue={newKey}
                onSelect={(val) => setNewKey(val as OverlaySubmitKey)}
              />
              <button
                type="submit"
                disabled={!newPattern.trim() || isUpdating("overlay_submit_app_rules")}
                className="px-3 py-1.5 text-sm rounded-md bg-logo-primary text-white disabled:opacity-40 cursor-pointer"
              >
                {t("settings.advanced.overlaySubmit.addRule")}
              </button>
            </form>

            {rules.length === 0 ? (
              <p className="text-xs text-text/50">
                {t("settings.advanced.overlaySubmit.emptyRules")}
              </p>
            ) : (
              <div className="space-y-1.5">
                {rules.map((rule, idx) => (
                  <div
                    key={`${rule.pattern}-${idx}`}
                    className="flex items-center gap-2 px-2.5 py-1.5 rounded-md border border-mid-gray/20 bg-mid-gray/5"
                  >
                    <span className="flex-1 min-w-0 truncate text-sm text-text">
                      {rule.pattern}
                    </span>
                    <Dropdown
                      options={keyOptions}
                      selectedValue={rule.key}
                      onSelect={(val) =>
                        handleUpdateRuleKey(idx, val as OverlaySubmitKey)
                      }
                      disabled={isUpdating("overlay_submit_app_rules")}
                    />
                    <button
                      type="button"
                      onClick={() => handleRemoveRule(idx)}
                      title={t("settings.advanced.overlaySubmit.removeRule")}
                      aria-label={t("settings.advanced.overlaySubmit.removeRule")}
                      disabled={isUpdating("overlay_submit_app_rules")}
                      className="p-1 text-text/60 hover:text-red-400 cursor-pointer"
                    >
                      <DikDeleteIcon className="w-4 h-4" />
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </SettingContainer>
      </>
    );
  });
