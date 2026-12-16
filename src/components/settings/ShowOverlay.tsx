import React from "react";
import { useTranslation } from "react-i18next";
import { Dropdown } from "../ui/Dropdown";
import { SettingContainer } from "../ui/SettingContainer";
import { Slider } from "../ui/Slider";
import { useSettings } from "../../hooks/useSettings";
import type { OverlayPosition, OverlayStyle } from "@/bindings";

interface ShowOverlayProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const ShowOverlay: React.FC<ShowOverlayProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const styleOptions = [
      {
        value: "none",
        label: t("settings.advanced.overlay.style.options.none"),
      },
      {
        value: "minimal",
        label: t("settings.advanced.overlay.style.options.minimal"),
      },
      {
        value: "live",
        label: t("settings.advanced.overlay.style.options.live"),
      },
    ];

    const positionOptions = [
      {
        value: "bottom",
        label: t("settings.advanced.overlay.position.options.bottom"),
      },
      {
        value: "top",
        label: t("settings.advanced.overlay.position.options.top"),
      },
    ];

    const selectedStyle = (getSetting("overlay_style") ||
      "live") as OverlayStyle;
    // Only "top" and "bottom" are selectable; anything else (empty, or a legacy
    // "none" from before the position was retired) falls back to "bottom".
    const selectedPosition: OverlayPosition =
      getSetting("overlay_position") === "top" ? "top" : "bottom";
    const overlayOpacity = getSetting("overlay_opacity") ?? 0.5;
    const floatingButtonOpacity =
      getSetting("floating_button_opacity") ?? 0.78;
    const floatingButtonSize = getSetting("floating_button_size") ?? 84;

    return (
      <>
        <SettingContainer
          title={t("settings.advanced.overlay.style.title")}
          description={t("settings.advanced.overlay.style.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
        >
          <Dropdown
            options={styleOptions}
            selectedValue={selectedStyle}
            onSelect={(value) =>
              updateSetting("overlay_style", value as OverlayStyle)
            }
            disabled={isUpdating("overlay_style")}
          />
        </SettingContainer>

        {selectedStyle !== "none" && (
          <>
            <SettingContainer
              title={t("settings.advanced.overlay.position.title")}
              description={t("settings.advanced.overlay.position.description")}
              descriptionMode={descriptionMode}
              grouped={grouped}
            >
              <Dropdown
                options={positionOptions}
                selectedValue={selectedPosition}
                onSelect={(value) =>
                  updateSetting("overlay_position", value as OverlayPosition)
                }
                disabled={isUpdating("overlay_position")}
              />
            </SettingContainer>

            <Slider
              value={overlayOpacity}
              onChange={(value: number) =>
                updateSetting("overlay_opacity", value)
              }
              min={0}
              max={1}
              step={0.05}
              label={t("settings.advanced.overlay.opacity.title")}
              description={t("settings.advanced.overlay.opacity.description")}
              descriptionMode={descriptionMode}
              grouped={grouped}
              formatValue={(value) => `${Math.round(value * 100)}%`}
              disabled={isUpdating("overlay_opacity")}
            />
          </>
        )}

        <Slider
          value={floatingButtonOpacity}
          onChange={(value: number) =>
            updateSetting("floating_button_opacity", value)
          }
          min={0.15}
          max={1}
          step={0.05}
          label={t("settings.advanced.floatingButton.opacity.title")}
          description={t(
            "settings.advanced.floatingButton.opacity.description",
          )}
          descriptionMode={descriptionMode}
          grouped={grouped}
          formatValue={(value) => `${Math.round(value * 100)}%`}
          disabled={isUpdating("floating_button_opacity")}
        />

        <Slider
          value={floatingButtonSize}
          onChange={(value: number) =>
            updateSetting("floating_button_size", value)
          }
          min={32}
          max={128}
          step={4}
          label={t("settings.advanced.floatingButton.size.title")}
          description={t("settings.advanced.floatingButton.size.description")}
          descriptionMode={descriptionMode}
          grouped={grouped}
          formatValue={(value) => `${Math.round(value)} px`}
          disabled={isUpdating("floating_button_size")}
        />
      </>
    );
  },
);
