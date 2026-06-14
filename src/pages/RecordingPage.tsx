import { useEffect, useMemo, useState } from "react";
import { recordingClient } from "../app/tauriClient";
import {
  ACTIVE_STATES,
  CONFIG_LOCKED_STATES,
  SEGMENT_OPTIONS,
  STARTABLE_STATES,
  simulatedFaultAcceptance,
} from "../features/recording/uiContract";
import type {
  AppErrorDto,
  AudioCapabilities,
  AudioDevice,
  MockFaultScenario,
  RecoveryReport,
  RecordingSnapshot,
  RecordingSourceMode,
  RecordingStatus,
  TranscriptionSnapshot,
  TranscriptionStatus,
} from "../types/recording";

const initialSnapshot: RecordingSnapshot = {
  sessionId: null,
  status: "idle",
  sourceMode: null,
  elapsedMs: 0,
  segmentDurationMinutes: 10,
  completedSegments: 0,
  simulated: true,
  message: "等待连接 Rust 录音核心。",
};

const initialTranscription: TranscriptionSnapshot = {
  sessionId: null,
  status: "unavailable",
  completedSegments: 0,
  totalSegments: 0,
  text: "",
  message: "转写后端尚未接入。",
};

const statusContent: Record<RecordingStatus, {
  label: string;
  description: string;
  recovery?: string;
}> = {
  idle: {
    label: "尚未录音",
    description: "选择录音来源、设备和下一次会话的分段时长。",
  },
  preparing: {
    label: "正在检查设备与权限",
    description: "尚未开始计时；保存目录、设备和权限必须全部通过。",
    recovery: "检查未通过时不会进入录音中状态。",
  },
  recording: {
    label: "录音中",
    description: "正在录制并按设置分段保存，请保持应用运行。",
  },
  paused: {
    label: "录音已暂停",
    description: "有效录音时长已停止增长，继续后接着当前会话。",
  },
  degraded: {
    label: "部分录音来源失效",
    description: "仍有音轨可继续保存，但不能显示为正常录音。",
    recovery: "请根据权威错误详情继续可用音轨，或停止并保留已有内容。",
  },
  stopping: {
    label: "正在安全停止",
    description: "正在结束会话；停止期间不能重复开始。",
    recovery: "等待权威快照进入已停止或无法继续。",
  },
  stopped: {
    label: "录音已停止",
    description: "录音会话已结束，请在下方确认文件位置和转写状态。",
  },
  failed: {
    label: "无法继续",
    description: "当前会话不能继续，不能假装仍在正常录音。",
    recovery: "检查已保留数据和故障原因，修复后开始新的录音会话。",
  },
};

const transcriptionStatusContent: Record<TranscriptionStatus, string> = {
  unavailable: "等待接入",
  idle: "等待录音完成",
  queued: "等待转写",
  running: "正在转写",
  partial: "部分完成",
  completed: "转写完成",
  failed: "转写失败",
};

function formatDuration(ms: number) {
  const seconds = Math.floor(ms / 1000);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;
  return [hours, minutes, rest].map((part) => String(part).padStart(2, "0")).join(":");
}

function maskIdentifier(value: string | null) {
  if (!value) return "尚未创建";
  return value.length > 4 ? `${value.slice(0, 4)}…••••` : "••••";
}

function sanitizeMessage(value: string) {
  return value
    .replace(/[0-9a-f]{8}-[0-9a-f-]{27,}/gi, "<会话标识已脱敏>")
    .replace(/[A-Za-z]:\\[^\s]+/g, "<本地路径已脱敏>")
    .replace(/\/(?:Users|home|private|var|tmp)\/[^\s]+/g, "<本地路径已脱敏>");
}

function parseAppError(cause: unknown): AppErrorDto {
  if (typeof cause === "string") {
    return {
      code: "unstructured_frontend_error",
      message: sanitizeMessage(cause),
      retryable: false,
      recoveryHint: "请以 Rust 返回的最新状态为准后重试。",
    };
  }
  if (cause && typeof cause === "object") {
    const candidate = cause as Partial<AppErrorDto>;
    return {
      code: typeof candidate.code === "string" ? sanitizeMessage(candidate.code) : "unknown_recording_error",
      message: typeof candidate.message === "string" ? sanitizeMessage(candidate.message) : "录音命令执行失败。",
      retryable: candidate.retryable === true,
      recoveryHint: typeof candidate.recoveryHint === "string" ? sanitizeMessage(candidate.recoveryHint) : null,
      contextId: typeof candidate.contextId === "string" ? maskIdentifier(candidate.contextId) : null,
      preservedData: typeof candidate.preservedData === "string" ? sanitizeMessage(candidate.preservedData) : null,
      affectedTracks: Array.isArray(candidate.affectedTracks) ? candidate.affectedTracks : undefined,
      recoveryActions: Array.isArray(candidate.recoveryActions)
        ? candidate.recoveryActions.map((action) => sanitizeMessage(action))
        : undefined,
    };
  }
  return {
    code: "unknown_recording_error",
    message: "录音命令执行失败。",
    retryable: false,
    recoveryHint: "请以 Rust 返回的最新状态为准后重试。",
  };
}

function trackLabel(track: string) {
  if (track === "microphone") return "麦克风";
  if (track === "system") return "电脑声音";
  if (track === "mixed") return "混音预览";
  return track;
}

function trackList(tracks?: string[]) {
  if (tracks === undefined) return "权威快照暂未提供";
  return tracks.length ? tracks.map(trackLabel).join("、") : "无";
}

function actionList(actions?: string[]) {
  if (actions === undefined) return "权威快照暂未提供";
  return actions.length ? actions.join("；") : "无";
}

function transcriptionProgress(snapshot: TranscriptionSnapshot) {
  if (snapshot.totalSegments <= 0) return null;
  return Math.min(100, Math.round((snapshot.completedSegments / snapshot.totalSegments) * 100));
}

export function RecordingPage() {
  const [capabilities, setCapabilities] = useState<AudioCapabilities | null>(null);
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [snapshot, setSnapshot] = useState(initialSnapshot);
  const [transcription, setTranscription] = useState(initialTranscription);
  const [selectedDevice, setSelectedDevice] = useState("");
  const [sourceMode, setSourceMode] = useState<RecordingSourceMode>("microphone_only");
  const [segmentMinutes, setSegmentMinutes] = useState(10);
  const [faultScenario, setFaultScenario] = useState<MockFaultScenario>("degraded");
  const [error, setError] = useState<AppErrorDto | null>(null);
  const [recentStateEvents, setRecentStateEvents] = useState<RecordingStatus[]>([]);
  const [recoveryReport, setRecoveryReport] = useState<RecoveryReport | null>(null);
  const [recoveryInspectionPending, setRecoveryInspectionPending] = useState(false);
  const [recoveryInspectionError, setRecoveryInspectionError] = useState<AppErrorDto | null>(null);

  const selectedDeviceInfo = devices.find((device) => device.id === selectedDevice);
  const isActive = ACTIVE_STATES.includes(snapshot.status);
  const configLocked = CONFIG_LOCKED_STATES.includes(snapshot.status);
  const dualSourceUnavailable = sourceMode === "microphone_and_system" && capabilities?.systemAudio === false;
  const deviceUnavailable = !selectedDeviceInfo?.available;
  const canStart = STARTABLE_STATES.includes(snapshot.status)
    && Boolean(selectedDevice)
    && !deviceUnavailable
    && !dualSourceUnavailable;
  const canPause = snapshot.status === "recording" || snapshot.status === "degraded";
  const canResume = snapshot.status === "paused";
  const canStop = isActive;
  const currentStatus = statusContent[snapshot.status];
  const displayedError = error ?? snapshot.persistentError ?? null;
  const displayedTranscriptionError = transcription.error ?? null;
  const transcriptionProgressValue = transcriptionProgress(transcription);
  const recordingFiles = snapshot.recordingFiles ?? [];
  const recordingDirectory = snapshot.recordingDirectory ?? null;
  const isActionableRecordingIssue = snapshot.status === "failed" || snapshot.status === "degraded";
  const issueSummary = displayedError
    ? isActionableRecordingIssue
      ? "录音遇到问题，请按提示停止或在高级信息中查看处理方式。"
      : "录音操作未完成，请查看提示后重试。"
    : currentStatus.recovery;
  const canSelectFault = Boolean(capabilities?.simulated)
    && (isActive || STARTABLE_STATES.includes(snapshot.status));
  const canInjectFault = Boolean(capabilities?.simulated)
    && (faultScenario === "dual_source_unavailable"
      ? STARTABLE_STATES.includes(snapshot.status)
      : isActive);
  const canClearFault = Boolean(capabilities?.simulated)
    && (snapshot.status === "degraded" || displayedError?.code === "mock_dual_source_unavailable");

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    async function connect() {
      try {
        const [nextCapabilities, nextDevices, nextSnapshot] = await Promise.all([
          recordingClient.getCapabilities(),
          recordingClient.listDevices(),
          recordingClient.getSnapshot(),
        ]);
        if (disposed) return;
        setCapabilities(nextCapabilities);
        setDevices(nextDevices);
        setSelectedDevice(nextDevices.find((device) => device.isDefault && device.available)?.id
          ?? nextDevices.find((device) => device.available)?.id
          ?? "");
        setSnapshot(nextSnapshot);
        unlisten = await recordingClient.onStateChanged((nextSnapshot) => {
          setRecentStateEvents((events) => [...events.slice(-5), nextSnapshot.status]);
          setSnapshot(nextSnapshot);
        });
      } catch (cause) {
        if (!disposed) setError(parseAppError(cause));
      }
    }

    void connect();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    async function connectTranscription() {
      try {
        const nextTranscription = await recordingClient.getTranscription(snapshot.sessionId);
        if (!disposed) setTranscription(nextTranscription);
      } catch {
        if (!disposed) {
          setTranscription((current) => ({
            ...initialTranscription,
            sessionId: snapshot.sessionId,
            text: current.sessionId === snapshot.sessionId ? current.text : "",
          }));
        }
      }

      try {
        unlisten = await recordingClient.onTranscriptionChanged((nextTranscription) => {
          if (!disposed) setTranscription(nextTranscription);
        });
      } catch {
        // The event is optional until the transcription backend is integrated.
      }
    }

    void connectTranscription();
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [snapshot.sessionId]);

  useEffect(() => {
    if (snapshot.status !== "recording" && snapshot.status !== "degraded") return;
    const timer = window.setInterval(async () => {
      try {
        setSnapshot(await recordingClient.getSnapshot(snapshot.sessionId));
      } catch (cause) {
        setError(parseAppError(cause));
      }
    }, 1000);
    return () => window.clearInterval(timer);
  }, [snapshot.sessionId, snapshot.status]);

  useEffect(() => {
    if (transcription.status !== "queued" && transcription.status !== "running") return;
    const timer = window.setInterval(async () => {
      try {
        setTranscription(await recordingClient.getTranscription(snapshot.sessionId));
      } catch {
        // Keep the last known progress when the optional transcription backend is unavailable.
      }
    }, 2000);
    return () => window.clearInterval(timer);
  }, [snapshot.sessionId, transcription.status]);

  const capabilityText = useMemo(() => {
    if (!capabilities) return "正在检查平台能力…";
    return sanitizeMessage(capabilities.note);
  }, [capabilities]);

  const startBlockReason = useMemo(() => {
    if (!selectedDevice) return "没有可用的麦克风，不能开始录音。";
    if (deviceUnavailable) return "所选麦克风当前不可用，请明确选择其他设备。";
    if (dualSourceUnavailable) return "电脑声音当前不可用，不能以双源模式开始；可明确改为仅麦克风。";
    if (!STARTABLE_STATES.includes(snapshot.status)) return "当前状态不能开始新的会话。";
    return "开始前，请确认已获得参会人员同意。";
  }, [deviceUnavailable, dualSourceUnavailable, selectedDevice, snapshot.status]);

  async function run(action: () => Promise<RecordingSnapshot>) {
    setError(null);
    try {
      setSnapshot(await action());
    } catch (cause) {
      setError(parseAppError(cause));
    }
  }

  async function inspectRecoveryCandidates() {
    setRecoveryInspectionPending(true);
    setRecoveryInspectionError(null);
    try {
      setRecoveryReport(await recordingClient.inspectRecoveryCandidates());
    } catch (cause) {
      setRecoveryInspectionError(parseAppError(cause));
    } finally {
      setRecoveryInspectionPending(false);
    }
  }

  return (
    <main className="shell">
      <header className="hero">
        <div className="app-identity">
          <img className="app-mark" src="/app-icon.svg" alt="" aria-hidden="true" />
          <div>
            <h1>会议纪要 App</h1>
            <p className="lede">录音与自动转文字</p>
          </div>
        </div>
        <div className="mode-summary">
          <span className="storage-badge">录音文件保存在本机</span>
        </div>
      </header>

      <section className={`status-card status-${snapshot.status}`} aria-labelledby="recording-status">
        <div className="status-copy" role="status" aria-live="polite" aria-atomic="true">
          <p className="status-kicker"><span className={`state-dot status-${snapshot.status}`} aria-hidden="true"></span>录音状态</p>
          <h2 id="recording-status" className="status-label">{currentStatus.label}</h2>
          <p className="status-message">{currentStatus.description}</p>
        </div>
        <div className="timer-wrap">
          <time className="timer" aria-label={`有效录音时长 ${formatDuration(snapshot.elapsedMs)}`}>
            {formatDuration(snapshot.elapsedMs)}
          </time>
          <span>有效录音时长 · 暂停期间不计时</span>
        </div>
        <div className="cockpit-actions">
          <div className="controls" aria-label="录音操作">
            {canStop ? (
              <button className="main-record-action stop-action" onClick={() => run(() => recordingClient.stop(snapshot.sessionId!))}>停止并保留</button>
            ) : (
              <button className="main-record-action primary" disabled={!canStart} onClick={() => run(() => recordingClient.start({
                microphoneDeviceId: selectedDevice,
                sourceMode,
                segmentDurationMinutes: segmentMinutes,
              }))}>开始录音</button>
            )}
            <button className="secondary-action" disabled={!canPause} onClick={() => run(() => recordingClient.pause(snapshot.sessionId!))}>暂停</button>
            <button className="secondary-action" disabled={!canResume} onClick={() => run(() => recordingClient.resume(snapshot.sessionId!))}>继续</button>
          </div>
          <p className={`control-hint ${canStart || canStop ? "" : "blocked"}`}>{canStop ? "停止后会保留已安全保存的录音内容。" : startBlockReason}</p>
        </div>
      </section>

      {issueSummary && (
        <section className={`recovery-box compact ${displayedError ? "is-error" : ""}`} role={displayedError ? "alert" : "note"}>
          <strong>{displayedError ? "需要处理" : "状态提示"}</strong>
          <p>{issueSummary}</p>
        </section>
      )}

      <section className="panel recording-files-panel" aria-labelledby="recording-files-heading">
        <div className="panel-heading recording-files-heading">
          <div>
            <h2 id="recording-files-heading">录音文件</h2>
            <p className="section-kicker">保存在本机</p>
          </div>
          <span className="file-count">{recordingFiles.length ? `${recordingFiles.length} 个文件` : "等待文件信息"}</span>
        </div>
        <dl className="recording-location">
          <div>
            <dt>保存位置</dt>
            <dd>{recordingDirectory ?? "后端尚未返回录音文件位置"}</dd>
          </div>
        </dl>
        {recordingFiles.length > 0 && (
          <ul className="recording-file-list">
            {recordingFiles.map((file, index) => (
              <li key={`${file.path}-${index}`}>
                <span>{file.segmentIndex === null || file.segmentIndex === undefined ? "录音文件" : `片段 ${file.segmentIndex + 1}`}</span>
                <code>{file.path}</code>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="panel transcript-panel" aria-labelledby="transcript-heading">
        <div className="panel-heading transcript-heading">
          <div>
            <h2 id="transcript-heading">会议文字记录</h2>
            <p className="section-kicker">自动转文字</p>
          </div>
          <span className={`transcript-status transcript-${transcription.status}`}>
            {transcriptionStatusContent[transcription.status]}
          </span>
        </div>
        {(transcription.status === "queued" || transcription.status === "running" || transcription.status === "partial") && (
          <div className="transcript-progress" aria-live="polite">
            <div className="progress-copy">
              <strong>{transcription.status === "partial" ? "部分片段转写失败" : "正在处理录音片段"}</strong>
              <span>{transcription.totalSegments > 0
                ? `${transcription.completedSegments}/${transcription.totalSegments} 个片段`
                : "正在准备转写任务"}</span>
            </div>
            {transcriptionProgressValue !== null && (
              <progress value={transcriptionProgressValue} max="100" aria-label={`转写进度 ${transcriptionProgressValue}%`}>
                {transcriptionProgressValue}%
              </progress>
            )}
          </div>
        )}
        {(displayedTranscriptionError || transcription.status === "failed") && (
          <div className="transcript-error" role="alert">
            <strong>转写失败</strong>
            <p>{displayedTranscriptionError
              ? sanitizeMessage(displayedTranscriptionError.message)
              : sanitizeMessage(transcription.message ?? "转写任务未完成。")}</p>
            <small>{displayedTranscriptionError?.recoveryHint
              ? sanitizeMessage(displayedTranscriptionError.recoveryHint)
              : "原始录音仍保存在本机，请稍后重试。"}</small>
          </div>
        )}
        {transcription.text ? (
          <article className="transcript-result">{transcription.text}</article>
        ) : (
          <div className="transcript-empty">
            <p>{transcription.message ?? "完成录音后，转写进度和文字结果会显示在这里。"}</p>
          </div>
        )}
      </section>

      <details className="recording-settings">
        <summary>
          <span>录音设置</span>
          <small>{sourceMode === "microphone_and_system" ? "麦克风和电脑声音" : "仅麦克风"} · 每 {segmentMinutes} 分钟分段</small>
        </summary>
        <div className="settings-content">
          <section className="panel control-panel" aria-labelledby="controls-heading">
          <div className="panel-heading">
            <div>
              <h2 id="controls-heading">录音控制</h2>
              <p className="section-kicker">录音设置</p>
            </div>
            <span className="segment-chip">每 {segmentMinutes} 分钟分段</span>
          </div>

          <fieldset disabled={configLocked}>
            <legend>录音来源</legend>
            <div className="source-options">
              <label className="source-option">
                <input
                  type="radio"
                  name="source-mode"
                  value="microphone_only"
                  checked={sourceMode === "microphone_only"}
                  onChange={() => setSourceMode("microphone_only")}
                />
                <span><strong>仅麦克风</strong><small>默认模式，保存麦克风单声道</small></span>
              </label>
              <label className="source-option">
                <input
                  type="radio"
                  name="source-mode"
                  value="microphone_and_system"
                  checked={sourceMode === "microphone_and_system"}
                  onChange={() => setSourceMode("microphone_and_system")}
                />
                <span><strong>麦克风和电脑声音</strong><small>双源任一不可用时不能开始</small></span>
              </label>
            </div>

            <label>
              麦克风设备
              <select value={selectedDevice} onChange={(event) => setSelectedDevice(event.target.value)}>
                {devices.length === 0 && <option value="">没有可用的麦克风</option>}
                {devices.map((device) => (
                  <option key={device.id} value={device.id} disabled={!device.available}>
                    {device.displayName}{device.isDefault ? "（系统默认）" : ""}{device.available ? "" : "（不可用）"}
                  </option>
                ))}
              </select>
            </label>

            <label>
              分段时长
              <select value={segmentMinutes} onChange={(event) => setSegmentMinutes(Number(event.target.value))}>
                {SEGMENT_OPTIONS.map((minutes) => (
                  <option key={minutes} value={minutes}>{minutes} 分钟{minutes === 10 ? "（默认）" : ""}</option>
                ))}
              </select>
              <small className="field-help">修改只对下一次录音生效；暂停时间不计入分段时长。</small>
            </label>
          </fieldset>

          </section>
        </div>
      </details>

      <details className="advanced-section">
        <summary>
          <span>高级信息与测试工具</span>
          <small>诊断、恢复候选和模拟故障</small>
        </summary>
        <div className="advanced-content">
        {(displayedError || currentStatus.recovery) && (
          <section className="panel issue-details" aria-labelledby="issue-details-heading">
            <div className="panel-heading">
              <div>
                <h2 id="issue-details-heading">错误与恢复详情</h2>
                <p className="section-kicker">工程信息</p>
              </div>
              <code>{displayedError?.code ?? snapshot.status}</code>
            </div>
            <p>{sanitizeMessage(displayedError?.message ?? currentStatus.recovery ?? snapshot.message)}</p>
            <dl className="fault-facts">
              <div><dt>受影响轨道</dt><dd>{trackList(displayedError?.affectedTracks ?? snapshot.failedTracks)}</dd></div>
              <div><dt>已保留数据</dt><dd>{displayedError?.preservedData ?? snapshot.preservedData ?? "权威快照暂未提供"}</dd></div>
              <div><dt>恢复动作</dt><dd>{displayedError?.recoveryActions
                ? actionList(displayedError.recoveryActions)
                : snapshot.recoveryActions
                  ? actionList(snapshot.recoveryActions)
                  : displayedError?.recoveryHint ?? "权威快照暂未提供"}</dd></div>
            </dl>
            <p className="preserved-note">模拟验证模式不会创建、覆盖或删除真实录音文件；这不是后端数据保留证据。</p>
          </section>
        )}
        <aside className="panel diagnostic" aria-labelledby="diagnostic-heading">
          <div className="panel-heading">
            <div>
              <h2 id="diagnostic-heading">诊断与片段状态</h2>
              <p className="section-kicker">脱敏显示</p>
            </div>
          </div>
          <dl>
            <div><dt>后端状态</dt><dd>{sanitizeMessage(snapshot.message)}</dd></div>
            <div><dt>平台能力</dt><dd>{capabilityText}</dd></div>
            <div><dt>会话引用</dt><dd>{maskIdentifier(snapshot.sessionId)}</dd></div>
            <div><dt>录音来源</dt><dd>{snapshot.sourceMode === "microphone_and_system" ? "麦克风和电脑声音" : snapshot.sourceMode === "microphone_only" ? "仅麦克风" : "尚未冻结"}</dd></div>
            <div><dt>本会话分段</dt><dd>{snapshot.segmentDurationMinutes} 分钟</dd></div>
            <div><dt>当前 segment_index</dt><dd>{snapshot.currentSegmentIndex ?? "权威快照暂未提供"}</dd></div>
            <div><dt>完成片段</dt><dd>{snapshot.completedSegments}</dd></div>
            <div><dt>最近安全保存</dt><dd>{snapshot.lastSavedAt ?? "权威快照暂未提供"}</dd></div>
            <div><dt>活动轨道</dt><dd>{trackList(snapshot.activeTracks)}</dd></div>
            <div><dt>失效轨道</dt><dd>{trackList(snapshot.failedTracks)}</dd></div>
            <div><dt>已保留数据</dt><dd>{snapshot.preservedData ?? "权威快照暂未提供"}</dd></div>
            <div><dt>恢复动作</dt><dd>{actionList(snapshot.recoveryActions)}</dd></div>
            <div><dt>脱敏保存位置</dt><dd>{recordingDirectory ? sanitizeMessage(recordingDirectory) : "权威快照暂未提供"}</dd></div>
            <div><dt>录音核心模式</dt><dd>{capabilities?.simulated ? "后端模拟模式" : "正式录音模式"}</dd></div>
            <div><dt>AI 与真实删除</dt><dd>未接入</dd></div>
          </dl>
        </aside>

      <section className="panel recovery-inspection" aria-labelledby="recovery-inspection-heading">
        <div className="panel-heading">
          <div>
            <h2 id="recovery-inspection-heading">只读恢复候选检查</h2>
            <p className="section-kicker">仅显示脱敏 pending 聚合报告</p>
          </div>
          <button
            type="button"
            disabled={recoveryInspectionPending}
            onClick={() => void inspectRecoveryCandidates()}
          >
            {recoveryInspectionPending ? "正在只读检查…" : "检查待恢复候选"}
          </button>
        </div>
        <p className="recovery-boundary">
          此操作仅检查候选，不会标记 pending、写库、改名或删除文件；结果不代表音频完整性已验证或恢复完成。
        </p>
        {recoveryInspectionError && (
          <p className="recovery-inspection-error" role="alert">
            只读检查失败：{recoveryInspectionError.message}
          </p>
        )}
        {recoveryReport ? (
          <>
            <dl className="recovery-aggregates" aria-live="polite">
              <div><dt>待恢复会话</dt><dd>{recoveryReport.pendingSessions}</dd></div>
              <div><dt>待恢复片段</dt><dd>{recoveryReport.pendingSegments}</dd></div>
              <div><dt>待恢复文件</dt><dd>{recoveryReport.pendingFiles}</dd></div>
              <div><dt>存在但未验证</dt><dd>{recoveryReport.presentUnverifiedFiles}</dd></div>
              <div><dt>缺失文件</dt><dd>{recoveryReport.missingFiles}</dd></div>
              <div><dt>不安全路径</dt><dd>{recoveryReport.unsafeFiles}</dd></div>
              <div><dt>检查失败</dt><dd>{recoveryReport.inspectionFailedFiles}</dd></div>
              <div><dt>完整性已验证</dt><dd>{recoveryReport.fileVerificationPerformed ? "是" : "否"}</dd></div>
            </dl>
            <p className="recovery-report-message">{sanitizeMessage(recoveryReport.message)}</p>
          </>
        ) : (
          <p className="recovery-report-empty">尚未执行只读候选检查。</p>
        )}
      </section>

      <section className="panel state-contract" aria-labelledby="state-contract-heading">
        <div className="panel-heading">
          <div>
            <h2 id="state-contract-heading">八种录音状态</h2>
            <p className="section-kicker">界面合同检查</p>
          </div>
          <span className="contract-note">当前状态由 Rust 快照决定</span>
        </div>
        <p className="state-event-trail" aria-live="polite">
          最近权威状态事件：{recentStateEvents.length ? recentStateEvents.join(" → ") : "尚未收到"}
        </p>
        <ul>
          {(Object.keys(statusContent) as RecordingStatus[]).map((status) => (
            <li key={status} className={snapshot.status === status ? "is-current" : ""}>
              <span className={`state-dot status-${status}`} aria-hidden="true"></span>
              <div><strong>{statusContent[status].label}</strong><small>{status}</small></div>
              <span>{snapshot.status === status ? "当前状态" : "已覆盖"}</span>
            </li>
          ))}
        </ul>
      </section>

      <section className="panel fault-contract" aria-labelledby="fault-contract-heading">
        <div className="panel-heading">
          <div>
            <h2 id="fault-contract-heading">模拟故障验收映射</h2>
            <p className="section-kicker">不依赖真实录音</p>
          </div>
          <span className="contract-note">仅修改模拟状态，不触发真实权限或文件写入</span>
        </div>
        <div className="fault-controls" aria-label="模拟故障注入">
          <label>
            模拟场景
            <select
              value={faultScenario}
              onChange={(event) => setFaultScenario(event.target.value as MockFaultScenario)}
              disabled={!canSelectFault}
            >
              <option value="degraded">双源中电脑声音轨失效</option>
              <option value="dual_source_unavailable">双源开始条件缺失</option>
              <option value="permission_denied">麦克风权限拒绝</option>
              <option value="save_failure">保存失败</option>
              <option value="sleep_interrupted">睡眠中断</option>
            </select>
          </label>
          <button
            className="danger"
            disabled={!canInjectFault}
            onClick={() => run(() => recordingClient.simulateFault(faultScenario))}
          >
            注入模拟故障
          </button>
          <button
            disabled={!canClearFault}
            onClick={() => run(() => recordingClient.simulateFault("clear"))}
          >
            模拟来源恢复
          </button>
        </div>
        <div className="fault-table-wrap">
          <table>
            <thead><tr><th>状态</th><th>模拟场景</th><th>前端可执行检查</th><th>当前证据</th></tr></thead>
            <tbody>
              {simulatedFaultAcceptance.map((item) => (
                <tr key={item.status}>
                  <td><code>{item.status}</code></td>
                  <td>{item.scenario}</td>
                  <td>{item.requiredEvidence}</td>
                  <td>{snapshot.status === item.status
                    ? "当前快照可检查"
                    : recentStateEvents.includes(item.status)
                      ? "本次原生状态事件已观察"
                      : item.status === "preparing" || item.status === "stopping"
                        ? "等待原生状态事件"
                      : "可通过上方模拟控制验证"}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
        </div>
      </details>
    </main>
  );
}
