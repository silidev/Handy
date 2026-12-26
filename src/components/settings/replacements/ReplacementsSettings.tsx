import React, { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  DikAddIcon,
  DikCloseIcon,
  DikDownloadIcon,
  DikUploadIcon,
} from "../../icons/DikIcons";
import { commands, type ReplacementRule } from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { notify } from "@/stores/noticeStore";
import { Button } from "../../ui/Button";
import { ImportModeModal } from "./ImportModeModal";

const DEFAULT_RULE: ReplacementRule = {
  from: "",
  to: "",
  whole_word: true,
  case_sensitive: false,
};

export const ReplacementsSettings: React.FC = () => {
  const { t } = useTranslation();
  const { getSetting, updateSetting, refreshSettings } = useSettings();
  const savedRules = getSetting("replacements") ?? [];
  const [rows, setRows] = useState<ReplacementRule[]>(savedRules);
  const [pendingImportPath, setPendingImportPath] = useState<string | null>(
    null,
  );
  const [isBusy, setIsBusy] = useState(false);
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const newRowInputRef = useRef<HTMLInputElement | null>(null);
  const focusLastRef = useRef(false);

  // Sync local draft whenever store updates (e.g. initial load or import).
  useEffect(() => {
    setRows(savedRules);
  }, [JSON.stringify(savedRules)]);

  // Live-refresh when CLI updates replacements while the app is running.
  useEffect(() => {
    const unlistenPromise = listen("replacements-updated", () => {
      void refreshSettings();
    });
    return () => {
      unlistenPromise.then((fn) => fn()).catch(() => {});
    };
  }, [refreshSettings]);

  useEffect(() => {
    if (focusLastRef.current && newRowInputRef.current) {
      newRowInputRef.current.focus();
      focusLastRef.current = false;
    }
  }, [rows.length]);

  useEffect(() => {
    return () => {
      if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
    };
  }, []);

  const persistRows = useCallback(
    (next: ReplacementRule[], immediate = false) => {
      if (saveTimerRef.current) clearTimeout(saveTimerRef.current);
      if (immediate) {
        void updateSetting("replacements", next);
      } else {
        saveTimerRef.current = setTimeout(() => {
          void updateSetting("replacements", next);
        }, 400);
      }
    },
    [updateSetting],
  );

  const handleFieldChange = (
    index: number,
    patch: Partial<ReplacementRule>,
    immediate = false,
  ) => {
    setRows((prev) => {
      const next = prev.map((row, i) =>
        i === index ? { ...row, ...patch } : row,
      );
      persistRows(next, immediate);
      return next;
    });
  };

  const handleAddRow = () => {
    focusLastRef.current = true;
    setRows((prev) => {
      const next = [...prev, { ...DEFAULT_RULE }];
      persistRows(next, true);
      return next;
    });
  };

  const handleRemoveRow = (index: number) => {
    setRows((prev) => {
      const next = prev.filter((_, i) => i !== index);
      persistRows(next, true);
      return next;
    });
  };

  const handleImportClick = async () => {
    try {
      const selected = await open({
        multiple: false,
        filters: [
          { name: "TSV", extensions: ["tsv", "txt"] },
          { name: "All", extensions: ["*"] },
        ],
      });
      if (typeof selected === "string" && selected.length > 0) {
        setPendingImportPath(selected);
      }
    } catch (error) {
      notify({
        title: t("settings.replacements.importError"),
        detail: String(error),
      });
    }
  };

  const handleConfirmImport = async (replaceAll: boolean) => {
    const path = pendingImportPath;
    setPendingImportPath(null);
    if (!path) return;
    setIsBusy(true);
    try {
      const result = await commands.importReplacementsTsv(path, replaceAll);
      if (result.status === "ok") {
        await refreshSettings();
        notify({
          title: t("settings.replacements.importSuccess", {
            total: result.data.total,
            added: result.data.added,
            skipped: result.data.skipped,
          }),
        });
      } else {
        notify({
          title: t("settings.replacements.importError"),
          detail: result.error,
        });
      }
    } finally {
      setIsBusy(false);
    }
  };

  const handleExportClick = async () => {
    try {
      const target = await save({
        defaultPath: "dictate_mappings.tsv",
        filters: [{ name: "TSV", extensions: ["tsv"] }],
      });
      if (!target) return;
      setIsBusy(true);
      const result = await commands.exportReplacementsTsv(target);
      if (result.status === "ok") {
        notify({
          title: t("settings.replacements.exportSuccess", {
            count: result.data,
          }),
        });
      } else {
        notify({
          title: t("settings.replacements.exportError"),
          detail: result.error,
        });
      }
    } catch (error) {
      notify({
        title: t("settings.replacements.exportError"),
        detail: String(error),
      });
    } finally {
      setIsBusy(false);
    }
  };

  return (
    <div className="w-full max-w-4xl h-full min-h-0 flex flex-col gap-3">
      <div className="flex flex-wrap items-start justify-between gap-3 shrink-0">
        <div className="flex flex-col gap-0.5">
          <h2 className="text-lg font-semibold text-text">
            {t("settings.replacements.title")}
          </h2>
          <p className="text-xs text-mid-gray">
            {t("settings.replacements.description")}
          </p>
        </div>

        <div className="flex items-center gap-2">
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void handleImportClick()}
            disabled={isBusy}
            title={t("settings.replacements.importTooltip")}
          >
            <DikUploadIcon className="w-4 h-4 me-1.5" />
            {t("settings.replacements.import")}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            onClick={() => void handleExportClick()}
            disabled={isBusy || rows.length === 0}
            title={t("settings.replacements.exportTooltip")}
          >
            <DikDownloadIcon className="w-4 h-4 me-1.5" />
            {t("settings.replacements.export")}
          </Button>
          <Button
            variant="primary"
            size="sm"
            onClick={handleAddRow}
            disabled={isBusy}
            title={t("settings.replacements.addTooltip")}
          >
            <DikAddIcon className="w-4 h-4 me-1.5" />
            {t("settings.replacements.add")}
          </Button>
        </div>
      </div>

      <div className="flex-1 min-h-0 overflow-y-auto rounded-lg border border-line bg-background">
        <table className="w-full border-collapse text-sm">
          <thead className="sticky top-0 z-10 bg-background border-b border-line shadow-xs">
            <tr className="text-xs font-semibold text-mid-gray">
              <th
                className="w-24 px-2 py-2.5 text-center"
                title={t("settings.replacements.columns.caseSensitiveTooltip")}
              >
                {t("settings.replacements.columns.caseSensitive")}
              </th>
              <th
                className="w-24 px-2 py-2.5 text-center"
                title={t("settings.replacements.columns.wholeWordTooltip")}
              >
                {t("settings.replacements.columns.wholeWord")}
              </th>
              <th className="px-2 py-2.5 text-start">
                {t("settings.replacements.columns.from")}
              </th>
              <th className="px-2 py-2.5 text-start">
                {t("settings.replacements.columns.to")}
              </th>
              <th className="w-12 px-2 py-2.5 text-center">
                <span className="sr-only">
                  {t("settings.replacements.columns.remove")}
                </span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.length === 0 ? (
              <tr>
                <td
                  colSpan={5}
                  className="px-4 py-8 text-center text-sm text-mid-gray"
                >
                  {t("settings.replacements.empty")}
                </td>
              </tr>
            ) : (
              rows.map((row, index) => (
                <tr
                  key={index}
                  className="border-b border-line/60 last:border-b-0 hover:bg-line/20"
                >
                  <td className="px-2 py-1.5 text-center">
                    <input
                      type="checkbox"
                      checked={row.case_sensitive}
                      onChange={(e) =>
                        handleFieldChange(
                          index,
                          { case_sensitive: e.target.checked },
                          true,
                        )
                      }
                      title={t(
                        "settings.replacements.columns.caseSensitiveTooltip",
                      )}
                      aria-label={t(
                        "settings.replacements.columns.caseSensitive",
                      )}
                      className="h-4 w-4 accent-logo-primary cursor-pointer"
                    />
                  </td>
                  <td className="px-2 py-1.5 text-center">
                    <input
                      type="checkbox"
                      checked={row.whole_word}
                      onChange={(e) =>
                        handleFieldChange(
                          index,
                          { whole_word: e.target.checked },
                          true,
                        )
                      }
                      title={t(
                        "settings.replacements.columns.wholeWordTooltip",
                      )}
                      aria-label={t("settings.replacements.columns.wholeWord")}
                      className="h-4 w-4 accent-logo-primary cursor-pointer"
                    />
                  </td>
                  <td className="px-2 py-1.5">
                    <input
                      ref={index === rows.length - 1 ? newRowInputRef : null}
                      type="text"
                      value={row.from}
                      onChange={(e) =>
                        handleFieldChange(index, { from: e.target.value })
                      }
                      onBlur={() => persistRows(rows, true)}
                      placeholder={t("settings.replacements.fromPlaceholder")}
                      className="w-full px-2 py-1 text-sm font-semibold bg-wash border border-line-strong rounded-md text-start transition-all duration-150 hover:bg-logo-primary/10 hover:border-logo-primary focus:outline-none focus:bg-logo-primary/20 focus:border-logo-primary"
                    />
                  </td>
                  <td className="px-2 py-1.5">
                    <input
                      type="text"
                      value={row.to}
                      onChange={(e) =>
                        handleFieldChange(index, { to: e.target.value })
                      }
                      onBlur={() => persistRows(rows, true)}
                      placeholder={t("settings.replacements.toPlaceholder")}
                      className="w-full px-2 py-1 text-sm font-semibold bg-wash border border-line-strong rounded-md text-start transition-all duration-150 hover:bg-logo-primary/10 hover:border-logo-primary focus:outline-none focus:bg-logo-primary/20 focus:border-logo-primary"
                    />
                  </td>
                  <td className="px-2 py-1.5 text-center">
                    <button
                      type="button"
                      onClick={() => handleRemoveRow(index)}
                      title={t("settings.replacements.removeTooltip")}
                      aria-label={t("settings.replacements.columns.remove")}
                      className="inline-flex h-7 w-7 items-center justify-center rounded-md text-mid-gray hover:bg-red-500/15 hover:text-red-500 transition-colors cursor-pointer"
                    >
                      <DikCloseIcon className="h-4 w-4" />
                    </button>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      {pendingImportPath && (
        <ImportModeModal
          filePath={pendingImportPath}
          onSelect={(replaceAll) => void handleConfirmImport(replaceAll)}
          onCancel={() => setPendingImportPath(null)}
        />
      )}
    </div>
  );
};
