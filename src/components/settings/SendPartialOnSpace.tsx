import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface SendPartialOnSpaceProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const SendPartialOnSpace: React.FC<SendPartialOnSpaceProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();

    const enabled = getSetting("send_partial_on_space") ?? false;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(next) => updateSetting("send_partial_on_space", next)}
        isUpdating={isUpdating("send_partial_on_space")}
        label={t("settings.general.shortcut.sendPartialOnSpace.title")}
        description={t(
          "settings.general.shortcut.sendPartialOnSpace.description",
        )}
        descriptionMode={descriptionMode}
        grouped={grouped}
      />
    );
  },
);
