import React from "react";

export interface DikIconProps extends React.SVGProps<SVGSVGElement> {
  size?: number | string;
}

const iconSize = (
  size?: number | string,
  width?: number | string,
  height?: number | string,
) => ({
  width: width ?? size ?? 24,
  height: height ?? size ?? 24,
});

const FilledIcon: React.FC<
  DikIconProps & { d: string; fillRule?: "evenodd" | "nonzero" | "inherit" }
> = ({
  d,
  fillRule,
  size,
  width,
  height,
  className,
  ...rest
}) => (
  <svg
    viewBox="0 0 24 24"
    fill="currentColor"
    aria-hidden="true"
    className={className}
    {...iconSize(size, width, height)}
    {...rest}
  >
    <path d={d} fillRule={fillRule} clipRule={fillRule} />
  </svg>
);

// Exact paths from DictateKeyboard res/drawable/ic_dictate_*.xml
export const DikHistoryIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M13,3c-4.97,0 -9,4.03 -9,9L1,12l3.89,3.89 0.07,0.14L9,12L6,12c0,-3.87 3.13,-7 7,-7s7,3.13 7,7 -3.13,7 -7,7c-1.93,0 -3.68,-0.79 -4.94,-2.06l-1.42,1.42C8.27,19.99 10.51,21 13,21c4.97,0 9,-4.03 9,-9s-4.03,-9 -9,-9zM12,8v5l4.25,2.52 0.77,-1.28 -3.52,-2.09L13.5,8L12,8z"
  />
);

export const DikPasteIcon: React.FC<DikIconProps> = ({
  size,
  width,
  height,
  className,
  ...rest
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    aria-hidden="true"
    className={className}
    {...iconSize(size, width, height)}
    {...rest}
  >
    <path
      d="M5.8,3.5H4.7C4.04,3.5 3.5,4.04 3.5,4.7v7.6c0,0.66 0.54,1.2 1.2,1.2h6.6c0.66,0 1.2,-0.54 1.2,-1.2V4.7c0,-0.66 -0.54,-1.2 -1.2,-1.2h-1.1"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
    <path
      d="M6.4,2h3.2c0.33,0 0.6,0.27 0.6,0.6v1.2c0,0.33 -0.27,0.6 -0.6,0.6H6.4c-0.33,0 -0.6,-0.27 -0.6,-0.6V2.6c0,-0.33 0.27,-0.6 0.6,-0.6z"
      stroke="currentColor"
      strokeWidth="1.2"
      strokeLinejoin="round"
    />
  </svg>
);

export const DikEnterIcon: React.FC<DikIconProps> = ({
  size,
  width,
  height,
  className,
  ...rest
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    aria-hidden="true"
    className={className}
    {...iconSize(size, width, height)}
    {...rest}
  >
    <path
      d="M12.5,3.5v4.8a1.2,1.2 0 0,1 -1.2,1.2H3.8M6.4,6.8L3.6,9.5l2.8,2.7"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const DikTranscribeIcon: React.FC<DikIconProps> = ({
  size,
  width,
  height,
  className,
  ...rest
}) => (
  <svg
    viewBox="0 0 16 16"
    fill="none"
    aria-hidden="true"
    className={className}
    {...iconSize(size, width, height)}
    {...rest}
  >
    <path
      d="M2.5,6.2v3.6M5,4.2v7.6M7.5,6.2v3.6"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
    />
    <path
      d="M9.6,8h4.1M11.6,5.8L13.8,8l-2.2,2.2"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const DikPauseIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon {...props} d="M6,19h4V5H6v14zM14,5v14h4V5h-4z" />
);

export const DikResumeIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon {...props} d="M8,5v14l11,-7z" />
);

export const DikStopIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon {...props} d="M7,7h10v10H7z" />
);

export const DikCloseIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M19,6.41L17.59,5 12,10.59 6.41,5 5,6.41 10.59,12 5,17.59 6.41,19 12,13.41 17.59,19 19,17.59 13.41,12z"
  />
);

export const DikCheckIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M9,16.17L4.83,12l-1.42,1.41L9,19 21,7l-1.41,-1.41z"
  />
);

export const DikCloudIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    fillRule="evenodd"
    d="M19.35,10.04C18.67,6.59 15.64,4 12,4 9.11,4 6.6,5.64 5.35,8.04 2.34,8.36 0,10.91 0,14c0,3.31 2.69,6 6,6h13c2.76,0 5,-2.24 5,-5 0,-2.64 -2.05,-4.78 -4.65,-4.96zM12,13.85c0.697,0,1.256,-0.563,1.256,-1.26L13.26,10.07c0,-0.697,-0.563,-1.26,-1.26,-1.26S10.74,9.373,10.74,10.07v2.52c0,0.697,0.563,1.26,1.26,1.26zM14.226,12.59c0,1.26,-1.067,2.142,-2.226,2.142S9.774,13.85,9.774,12.59L9.06,12.59c0,1.432,1.142,2.617,2.52,2.822L11.58,16.79h0.84v-1.378c1.378,-0.202,2.52,-1.386,2.52,-2.822h-0.714z"
  />
);

// Material Filled paths matching DictateKeyboard Compose Icons.Filled.*
export const DikCopyIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M16,1H4c-1.1,0 -2,0.9 -2,2v14h2V3h12V1zM19,5H8c-1.1,0 -2,0.9 -2,2v14c0,1.1 0.9,2 2,2h11c1.1,0 2,-0.9 2,-2V7c0,-1.1 -0.9,-2 -2,-2zM19,21H8V7h11v14z"
  />
);

export const DikDeleteIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M6,19c0,1.1 0.9,2 2,2h8c1.1,0 2,-0.9 2,-2V7H6v12zM8,9h8v10H8V9zM15.5,4l-1,-1h-5l-1,1H5v2h14V4h-3.5z"
  />
);

export const DikRetryIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M12,6v3l4,-4 -4,-4v3c-4.42,0 -8,3.58 -8,8 0,1.57 0.46,3.03 1.24,4.26L6.7,14.8c-0.45,-0.83 -0.7,-1.79 -0.7,-2.8 0,-3.31 2.69,-6 6,-6zM18.76,7.74L17.3,9.2c0.44,0.84 0.7,1.79 0.7,2.8 0,3.31 -2.69,6 -6,6v-3l-4,4 4,4v-3c4.42,0 8,-3.58 8,-8 0,-1.57 -0.46,-3.03 -1.24,-4.26z"
  />
);

export const DikSettingsIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M19.14,12.94c0.04,-0.3 0.06,-0.61 0.06,-0.94c0,-0.32 -0.02,-0.64 -0.07,-0.94l2.03,-1.58c0.18,-0.14 0.23,-0.41 0.12,-0.61l-1.92,-3.32c-0.12,-0.22 -0.37,-0.29 -0.59,-0.22l-2.39,0.96c-0.5,-0.38 -1.03,-0.7 -1.62,-0.94L14.4,2.81c-0.04,-0.24 -0.24,-0.41 -0.48,-0.41h-3.84c-0.24,0 -0.43,0.17 -0.47,0.41L9.25,5.35C8.66,5.59 8.12,5.92 7.63,6.29L5.24,5.33c-0.22,-0.08 -0.47,0 -0.59,0.22L2.74,8.87C2.62,9.08 2.66,9.34 2.86,9.48l2.03,1.58C4.84,11.36 4.8,11.69 4.8,12s0.02,0.64 0.07,0.94l-2.03,1.58c-0.18,0.14 -0.23,0.41 -0.12,0.61l1.92,3.32c0.12,0.22 0.37,0.29 0.59,0.22l2.39,-0.96c0.5,0.38 1.03,0.7 1.62,0.94l0.36,2.54c0.05,0.24 0.24,0.41 0.48,0.41h3.84c0.24,0 0.44,-0.17 0.47,-0.41l0.36,-2.54c0.59,-0.24 1.13,-0.56 1.62,-0.94l2.39,0.96c0.22,0.08 0.47,0 0.59,-0.22l1.92,-3.32c0.12,-0.22 0.07,-0.47 -0.12,-0.61L19.14,12.94zM12,15.6c-1.98,0 -3.6,-1.62 -3.6,-3.6s1.62,-3.6 3.6,-3.6s3.6,1.62 3.6,3.6S13.98,15.6 12,15.6z"
  />
);

export const DikSwapHorizIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M6.99,11L3,15l3.99,4v-3H14v-2H6.99v-3zM21,9l-3.99,-4v3H10v2h7.01v3L21,9z"
  />
);

export const DikInfoIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M12,2C6.48,2 2,6.48 2,12s4.48,10 10,10 10,-4.48 10,-10S17.52,2 12,2zM13,17h-2v-6h2v6zM13,9h-2L11,7h2v2z"
  />
);

export const DikAddIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon {...props} d="M19,13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z" />
);

export const DikDownloadIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon {...props} d="M19,9h-4V3H9v6H5l7,7 7,-7zM5,18v2h14v-2H5z" />
);

export const DikUploadIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon {...props} d="M9,16h6v-6h4l-7,-7 -7,7h4v6zM5,18h14v2H5v-2z" />
);

export const DikRefreshIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M17.65,6.35C16.2,4.9 14.21,4 12,4c-4.42,0 -7.99,3.58 -7.99,8s3.57,8 7.99,8c3.73,0 6.84,-2.55 7.73,-6h-2.08c-0.82,2.33 -3.04,4 -5.65,4 -3.31,0 -6,-2.69 -6,-6s2.69,-6 6,-6c1.66,0 3.14,0.69 4.22,1.78L13,11h7V4l-2.35,2.35z"
  />
);

export const DikSearchIcon: React.FC<DikIconProps> = (props) => (
  <FilledIcon
    {...props}
    d="M15.5,14h-0.79l-0.28,-0.27C15.41,12.59 16,11.11 16,9.5 16,5.91 13.09,3 9.5,3S3,5.91 3,9.5 5.91,16 9.5,16c1.61,0 3.09,-0.59 4.23,-1.57l0.27,0.28v0.79l5,4.99L20.49,19l-4.99,-5zM9.5,14C7.01,14 5,11.99 5,9.5S7.01,5 9.5,5 14,7.01 14,9.5 11.99,14 9.5,14z"
  />
);
