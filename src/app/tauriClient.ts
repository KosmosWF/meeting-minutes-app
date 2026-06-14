import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AudioCapabilities,
  AudioDevice,
  MockFaultScenario,
  RecoveryReport,
  RecordingSnapshot,
  StartRecordingRequest,
  TranscriptionSnapshot,
} from "../types/recording";

export const recordingClient = {
  getCapabilities: () => invoke<AudioCapabilities>("recording_get_capabilities"),
  listDevices: () => invoke<AudioDevice[]>("recording_list_devices"),
  start: (request: StartRecordingRequest) =>
    invoke<RecordingSnapshot>("recording_start", { request }),
  pause: (sessionId: string) =>
    invoke<RecordingSnapshot>("recording_pause", { sessionId }),
  resume: (sessionId: string) =>
    invoke<RecordingSnapshot>("recording_resume", { sessionId }),
  stop: (sessionId: string) =>
    invoke<RecordingSnapshot>("recording_stop", { sessionId }),
  getSnapshot: (sessionId?: string | null) =>
    invoke<RecordingSnapshot>("recording_get_snapshot", { sessionId }),
  inspectRecoveryCandidates: () =>
    invoke<RecoveryReport>("recording_recover"),
  simulateFault: (scenario: MockFaultScenario) =>
    invoke<RecordingSnapshot>("recording_simulate_fault", { scenario }),
  getTranscription: (sessionId?: string | null) =>
    invoke<TranscriptionSnapshot>("transcription_get_snapshot", { sessionId }),
  onStateChanged: (handler: (snapshot: RecordingSnapshot) => void): Promise<UnlistenFn> =>
    listen<RecordingSnapshot>("recording://state-changed", (event) => handler(event.payload)),
  onTranscriptionChanged: (handler: (snapshot: TranscriptionSnapshot) => void): Promise<UnlistenFn> =>
    listen<TranscriptionSnapshot>("transcription://state-changed", (event) => handler(event.payload)),
};
