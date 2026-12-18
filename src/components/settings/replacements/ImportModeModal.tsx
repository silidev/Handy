import React from "react";
import { useTranslation } from "react-i18next";
import { Button } from "../../ui/Button";

interface ImportModeModalProps {
  filePath: string;
  onSelect: (replaceAll: boolean) => void;
  onCancel: () => void;
}

export const ImportModeModal: React.FC<ImportModeModalProps> = ({
  filePath,
  onSelect,
  onCancel,
}) => {
  const { t } = useTranslation();

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/50 p-4"
      role="dialog"
      aria-modal="true"
      aria-labelledby="import-replacements-title"
    >
      <div className="w-full max-w-md rounded-xl border border-line bg-background p-5 shadow-xl flex flex-col gap-4">
        <div className="flex flex-col gap-1">
          <h3
            id="import-replacements-title"
            className="text-base font-semibold text-text"
          >
            {t("settings.replacements.importModal.title")}
          </h3>
          <p className="text-xs text-mid-gray break-all">{filePath}</p>
          <p className="text-sm text-text/85 mt-1">
            {t("settings.replacements.importModal.description")}
          </p>
        </div>

        <div className="flex flex-col gap-2">
          <Button
            variant="primary"
            size="md"
            onClick={() => onSelect(false)}
            title={t("settings.replacements.importModal.mergeTooltip")}
          >
            {t("settings.replacements.importModal.merge")}
          </Button>
          <Button
            variant="secondary"
            size="md"
            onClick={() => onSelect(true)}
            title={t("settings.replacements.importModal.replaceTooltip")}
          >
            {t("settings.replacements.importModal.replace")}
          </Button>
          <Button variant="ghost" size="md" onClick={onCancel}>
            {t("settings.replacements.importModal.cancel")}
          </Button>
        </div>
      </div>
    </div>
  );
};
