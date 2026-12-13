import React, { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

const FORK_GITHUB_URL = "https://github.com/silidev/Handy";

interface UpdateCheckerProps {
  className?: string;
}

const UpdateChecker: React.FC<UpdateCheckerProps> = ({ className = "" }) => {
  const { t } = useTranslation();

  const openForkRepo = () => {
    void openUrl(FORK_GITHUB_URL).catch((error) => {
      console.error("Failed to open fork GitHub page:", error);
    });
  };

  useEffect(() => {
    const updateUnlisten = listen("check-for-updates", () => {
      openForkRepo();
    });

    return () => {
      updateUnlisten.then((fn) => fn());
    };
  }, []);

  return (
    <div className={`flex items-center gap-3 ${className}`}>
      <button
        onClick={openForkRepo}
        className="transition-colors tabular-nums text-ink-2 hover:text-text"
      >
        {t("footer.checkForUpdates")}
      </button>
    </div>
  );
};

export default UpdateChecker;
