// Number formats shared by the UI: times in seconds, sizes in KB or MB.

export const secs = (ms: number): string => `${(ms / 1000).toFixed(2)} s`;

export const size = (bytes: number): string =>
  // 999.5 KB and up would round to "1000 KB", so they show as MB.
  bytes >= 999_500 ? `${(bytes / 1e6).toFixed(1)} MB` : `${Math.round(bytes / 1e3)} KB`;
