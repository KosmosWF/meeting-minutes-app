export type RecordingStatus =
  | "idle"
  | "preparing"
  | "recording"
  | "paused"
  | "degraded"
  | "stopping"
  | "stopped"
  | "failed";

export type RecordingSourceMode = "microphone_only" | "microphone_and_system";
export type PermissionState = "granted" | "denied" | "not_determined" | "unavailable";
export type RecordingTrackRole = "microphone" | "system" | "mixed";
export type TranscriptionStatus =
  | "unavailable"
  | "idle"
  | "queued"
  | "running"
  | "partial"
  | "completed"
  | "failed";
export type MockFaultScenario =
  | "degraded"
  | "dual_source_unavailable"
  | "permission_denied"
  | "save_failure"
  | "sleep_interrupted"
  | "clear";

export interface AppErrorDto {
  code: string;
  message: string;
  retryable: boolean;
  recoveryHint?: string | null;
  contextId?: string | null;
  preservedData?: string | null;
  affectedTracks?: RecordingTrackRole[];
  recoveryActions?: string[];
}

export interface AudioCapabilities {
  platform: string;
  microphone: boolean;
  systemAudio: boolean;
  microphonePermission: PermissionState;
  systemAudioPermission: PermissionState;
  simulated: boolean;
  note: string;
}

export interface AudioDevice {
  id: string;
  displayName: string;
  isDefault: boolean;
  available: boolean;
}

export interface RecordingSnapshot {
  sessionId: string | null;
  status: RecordingStatus;
  sourceMode: RecordingSourceMode | null;
  elapsedMs: number;
  segmentDurationMinutes: number;
  completedSegments: number;
  currentSegmentIndex?: number | null;
  lastSavedAt?: string | null;
  activeTracks?: RecordingTrackRole[];
  failedTracks?: RecordingTrackRole[];
  preservedData?: string | null;
  recoveryActions?: string[];
  persistentError?: AppErrorDto | null;
  recordingDirectory?: string | null;
  recordingFiles?: RecordingFile[];
  simulated: boolean;
  message: string;
}

export interface RecordingFile {
  path: string;
  role?: RecordingTrackRole | null;
  segmentIndex?: number | null;
}

export interface TranscriptionSnapshot {
  sessionId: string | null;
  status: TranscriptionStatus;
  completedSegments: number;
  totalSegments: number;
  text: string;
  message?: string | null;
  error?: AppErrorDto | null;
}

export interface RecoveryReport {
  pendingSessions: number;
  pendingSegments: number;
  pendingFiles: number;
  presentUnverifiedFiles: number;
  missingFiles: number;
  unsafeFiles: number;
  inspectionFailedFiles: number;
  fileInspectionPerformed: boolean;
  fileVerificationPerformed: boolean;
  message: string;
}

export interface StartRecordingRequest {
  microphoneDeviceId: string;
  sourceMode: RecordingSourceMode;
  segmentDurationMinutes?: number;
  outputDirectory?: string;
}
