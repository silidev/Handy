import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  DikAddIcon,
  DikCloudIcon,
  DikDeleteIcon,
} from "@/components/icons/DikIcons";
import {
  commands,
  type RemoteAsrApiFormat,
  type RemoteAsrProfile,
} from "@/bindings";
import { useSettings } from "@/hooks/useSettings";
import { useModelStore } from "@/stores/modelStore";
import {
  Dropdown,
  SettingContainer,
  SettingsGroup,
  ToggleSwitch,
} from "@/components/ui";
import { Button } from "@/components/ui/Button";
import { Input } from "@/components/ui/Input";

const DEFAULT_PROFILE_IDS = new Set([
  "azure-mai-2-5",
  "openai-whisper",
  "gemini-flash",
]);

export const RemoteAsrSettings: React.FC = () => {
  const { t } = useTranslation();
  const { settings, refreshSettings } = useSettings();
  const profiles = settings?.remote_asr_profiles ?? [];
  const apiKeys = settings?.remote_asr_api_keys ?? {};

  const [selectedId, setSelectedId] = useState<string>(
    profiles[0]?.id ?? "azure-mai-2-5",
  );
  const activeProfile =
    profiles.find((p) => p.id === selectedId) ?? profiles[0];

  const [label, setLabel] = useState("");
  const [apiFormat, setApiFormat] =
    useState<RemoteAsrApiFormat>("azure_speech");
  const [baseUrl, setBaseUrl] = useState("");
  const [model, setModel] = useState("");
  const [apiVersion, setApiVersion] = useState("");
  const [apiKey, setApiKey] = useState("");
  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{
    ok: boolean;
    message: string;
  } | null>(null);

  useEffect(() => {
    if (!activeProfile) return;
    setSelectedId(activeProfile.id);
    setLabel(activeProfile.label);
    setApiFormat(activeProfile.api_format ?? "azure_speech");
    setBaseUrl(activeProfile.base_url);
    setModel(activeProfile.model);
    setApiVersion(activeProfile.api_version ?? "");
    setApiKey(apiKeys[activeProfile.id] ?? "");
    setTestResult(null);
  }, [activeProfile?.id]);

  if (!activeProfile) return null;

  const persistProfile = async (next: RemoteAsrProfile) => {
    const res = await commands.saveRemoteAsrProfile(next);
    if (res.status === "ok") {
      await refreshSettings();
      await useModelStore.getState().loadModels();
    }
  };

  const handleSaveFields = async (overrides?: Partial<RemoteAsrProfile>) => {
    await persistProfile({
      ...activeProfile,
      label: label.trim() || activeProfile.label,
      api_format: apiFormat,
      base_url: baseUrl.trim(),
      model: model.trim(),
      api_version:
        apiFormat === "azure_speech" && apiVersion.trim()
          ? apiVersion.trim()
          : null,
      ...overrides,
    });
  };

  const handleApiKeyBlur = async () => {
    await commands.setRemoteAsrApiKey(activeProfile.id, apiKey);
    await refreshSettings();
  };

  const handleAddProfile = async () => {
    const id = `custom-${Date.now()}`;
    const next: RemoteAsrProfile = {
      id,
      label: t("settings.models.remote.newProfileName"),
      api_format: "azure_speech",
      base_url: "https://westeurope.api.cognitive.microsoft.com",
      model: "MAI-Transcribe-2.5",
      api_version: "2025-10-15",
      enabled: false,
    };
    await persistProfile(next);
    setSelectedId(id);
  };

  const handleDeleteProfile = async () => {
    if (DEFAULT_PROFILE_IDS.has(activeProfile.id)) return;
    const res = await commands.deleteRemoteAsrProfile(activeProfile.id);
    if (res.status === "ok") {
      await refreshSettings();
      await useModelStore.getState().loadModels();
      setSelectedId("azure-mai-2-5");
    }
  };

  const handleTest = async () => {
    setTesting(true);
    setTestResult(null);
    await handleSaveFields();
    await commands.setRemoteAsrApiKey(activeProfile.id, apiKey);
    const res = await commands.testRemoteAsrConnection(activeProfile.id);
    setTesting(false);
    if (res.status === "ok") {
      setTestResult({
        ok: true,
        message: t("settings.models.remote.testSuccess"),
      });
    } else {
      setTestResult({ ok: false, message: res.error });
    }
  };

  const formatOptions = [
    {
      value: "azure_speech",
      label: t("settings.models.remote.formats.azureSpeech"),
    },
    {
      value: "open_ai_whisper",
      label: t("settings.models.remote.formats.openAiWhisper"),
    },
    {
      value: "gemini",
      label: t("settings.models.remote.formats.gemini"),
    },
  ];

  return (
    <div className="mt-6">
      <SettingsGroup
        title={t("settings.models.remote.title")}
        description={t("settings.models.remote.description")}
      >
        <SettingContainer
          title={t("settings.models.remote.profile.title")}
          description={t("settings.models.remote.profile.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <div className="flex items-center gap-2">
            <Dropdown
              options={profiles.map((p) => ({
                value: p.id,
                label: p.label,
              }))}
              selectedValue={activeProfile.id}
              onSelect={(v) => setSelectedId(v)}
            />
            <Button
              variant="secondary"
              size="sm"
              onClick={handleAddProfile}
              title={t("settings.models.remote.addProfile")}
            >
              <DikAddIcon className="size-4" aria-hidden="true" />
            </Button>
            {!DEFAULT_PROFILE_IDS.has(activeProfile.id) && (
              <Button
                variant="secondary"
                size="sm"
                onClick={handleDeleteProfile}
                title={t("settings.models.remote.deleteProfile")}
              >
                <DikDeleteIcon className="size-4" aria-hidden="true" />
              </Button>
            )}
          </div>
        </SettingContainer>

        <ToggleSwitch
          checked={activeProfile.enabled ?? false}
          onChange={(enabled) => handleSaveFields({ enabled })}
          label={t("settings.models.remote.enabled.title")}
          description={t("settings.models.remote.enabled.description")}
          descriptionMode="tooltip"
          grouped={true}
        />

        <SettingContainer
          title={t("settings.models.remote.format.title")}
          description={t("settings.models.remote.format.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <Dropdown
            options={formatOptions}
            selectedValue={apiFormat}
            onSelect={(v) => {
              const nextFormat = v as RemoteAsrApiFormat;
              setApiFormat(nextFormat);
              void handleSaveFields({ api_format: nextFormat });
            }}
          />
        </SettingContainer>

        <SettingContainer
          title={t("settings.models.remote.label.title")}
          description={t("settings.models.remote.label.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <Input
            type="text"
            value={label}
            onChange={(e) => setLabel(e.target.value)}
            onBlur={() => void handleSaveFields()}
            className="min-w-[220px]"
          />
        </SettingContainer>

        <SettingContainer
          title={t("settings.models.remote.baseUrl.title")}
          description={t("settings.models.remote.baseUrl.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <Input
            type="text"
            value={baseUrl}
            onChange={(e) => setBaseUrl(e.target.value)}
            onBlur={() => void handleSaveFields()}
            className="min-w-[260px]"
          />
        </SettingContainer>

        <SettingContainer
          title={t("settings.models.remote.model.title")}
          description={t("settings.models.remote.model.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <Input
            type="text"
            value={model}
            onChange={(e) => setModel(e.target.value)}
            onBlur={() => void handleSaveFields()}
            className="min-w-[220px]"
          />
        </SettingContainer>

        {apiFormat === "azure_speech" && (
          <SettingContainer
            title={t("settings.models.remote.apiVersion.title")}
            description={t("settings.models.remote.apiVersion.description")}
            descriptionMode="tooltip"
            layout="horizontal"
            grouped={true}
          >
            <Input
              type="text"
              value={apiVersion}
              onChange={(e) => setApiVersion(e.target.value)}
              onBlur={() => void handleSaveFields()}
              placeholder="2025-10-15"
              className="min-w-[160px]"
            />
          </SettingContainer>
        )}

        <SettingContainer
          title={t("settings.models.remote.apiKey.title")}
          description={t("settings.models.remote.apiKey.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <Input
            type="password"
            value={apiKey}
            onChange={(e) => setApiKey(e.target.value)}
            onBlur={() => void handleApiKeyBlur()}
            placeholder={t("settings.models.remote.apiKey.placeholder")}
            className="min-w-[220px]"
          />
        </SettingContainer>

        <SettingContainer
          title={t("settings.models.remote.test.title")}
          description={t("settings.models.remote.test.description")}
          descriptionMode="tooltip"
          layout="horizontal"
          grouped={true}
        >
          <div className="flex flex-col items-end gap-1">
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void handleTest()}
              disabled={testing}
            >
              <DikCloudIcon className="mr-1.5 size-4" aria-hidden="true" />
              {testing
                ? t("settings.models.remote.testing")
                : t("settings.models.remote.testButton")}
            </Button>
            {testResult && (
              <span
                className={`max-w-[280px] text-right text-xs ${
                  testResult.ok ? "text-emerald-500" : "text-red-500"
                }`}
              >
                {testResult.message}
              </span>
            )}
          </div>
        </SettingContainer>
      </SettingsGroup>
    </div>
  );
};
