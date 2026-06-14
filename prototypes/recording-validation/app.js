const stateDefinitions = {
  idle: {
    label: "未录音",
    kicker: "准备就绪",
    title: "尚未录音",
    description: "选择录音来源与麦克风，然后开始一次新的录音。",
    hint: "开始前，请确认已获得参会人员同意。",
  },
  preparing: {
    label: "准备中",
    kicker: "正在准备",
    title: "正在检查设备与权限…",
    description: "正在确认保存目录、麦克风和系统音频权限。",
    hint: "检查完成前不会开始计时或写入音频。",
  },
  recording: {
    label: "录音中",
    kicker: "实时录制",
    title: "正在录音",
    description: "麦克风与电脑声音正在分别写入本地片段。",
    hint: "录音正在本地保存，暂停期间有效时长会停止。",
  },
  paused: {
    label: "已暂停",
    kicker: "录音暂停",
    title: "录音已暂停",
    description: "已有片段保持安全，继续后会接着写入当前片段。",
    hint: "暂停期间不会写入声音，也不会增加有效录音时长。",
  },
  stopping: {
    label: "正在停止",
    kicker: "正在安全保存",
    title: "正在保存最后一个片段…",
    description: "正在排空缓冲区并关闭音频文件，请勿退出。",
    hint: "停止期间所有操作暂时不可用。",
  },
  stopped: {
    label: "已停止",
    kicker: "保存完成",
    title: "录音已安全保存",
    description: "所有已完成片段均已关闭，可以打开保存位置检查。",
    hint: "本阶段原型不会进入处理页。",
  },
  degraded: {
    label: "部分失效",
    kicker: "需要注意",
    title: "部分录音来源失效",
    description: "电脑声音仍在录制；麦克风已断开。",
    hint: "可继续保存可用音轨，或停止并保留已有内容。",
    alert: {
      level: "warning",
      title: "麦克风“MacBook Air 麦克风”已断开",
      body: "从 00:12:18 起，麦克风声音不会被录入；电脑声音仍在可靠写盘。",
      preserved: "已安全保存 1 个片段，当前片段中的电脑声音仍会保留。",
    },
  },
  failed: {
    label: "无法继续",
    kicker: "录音中断",
    title: "录音无法继续",
    description: "保存位置不可写，录音已经停止。",
    hint: "修复问题后需要开始一个新的录音会话。",
    alert: {
      level: "error",
      title: "当前片段保存失败",
      body: "系统无法继续写入保存目录，请检查磁盘空间与文件夹权限。",
      preserved: "此前 2 个片段已保留，可打开保存位置检查。",
    },
  },
};

const stateOrder = ["idle", "preparing", "recording", "paused", "stopping", "stopped", "degraded", "failed"];
const recordingStates = new Set(["recording", "paused", "degraded"]);
const lockedStates = new Set(["preparing", "stopping", "stopped", "failed"]);

let snapshot = {
  state: "idle",
  elapsedSeconds: 0,
  source: "microphone",
  device: "macbook",
  segmentMinutes: 10,
  segmentIndex: null,
  segmentsSaved: 0,
  lastSaved: null,
  activeTracks: 0,
  alert: null,
};

let timer = null;

const elements = {
  orb: document.querySelector("#status-orb"),
  kicker: document.querySelector("#status-kicker"),
  title: document.querySelector("#status-title"),
  description: document.querySelector("#status-description"),
  elapsed: document.querySelector("#elapsed"),
  alert: document.querySelector("#alert"),
  alertTitle: document.querySelector("#alert-title"),
  alertBody: document.querySelector("#alert-body"),
  alertPreserved: document.querySelector("#alert-preserved"),
  primary: document.querySelector("#primary-action"),
  primaryLabel: document.querySelector("#primary-action .button-label"),
  primaryIcon: document.querySelector("#primary-action .button-icon"),
  secondary: document.querySelector("#secondary-action"),
  stop: document.querySelector("#stop-action"),
  hint: document.querySelector("#control-hint"),
  sources: document.querySelectorAll('input[name="source"]'),
  sourceFieldset: document.querySelector("#source-fieldset"),
  device: document.querySelector("#device-select"),
  deviceStatus: document.querySelector("#device-status"),
  segmentDuration: document.querySelector("#segment-duration"),
  headerSegmentDuration: document.querySelector("#header-segment-duration"),
  formatSummary: document.querySelector("#format-summary"),
  saveSummary: document.querySelector("#save-summary"),
  saveBadge: document.querySelector("#save-badge"),
  segmentIndex: document.querySelector("#segment-index"),
  segmentCount: document.querySelector("#segment-count"),
  lastSaved: document.querySelector("#last-saved"),
  stateList: document.querySelector("#state-list"),
  reset: document.querySelector("#reset-button"),
  dialog: document.querySelector("#dialog-backdrop"),
  dialogCancel: document.querySelector("#dialog-cancel"),
  dialogConfirm: document.querySelector("#dialog-confirm"),
  snapshotTime: document.querySelector("#snapshot-time"),
  snapshotState: document.querySelector("#snapshot-state"),
  snapshotSource: document.querySelector("#snapshot-source"),
  snapshotTracks: document.querySelector("#snapshot-tracks"),
  snapshotSegments: document.querySelector("#snapshot-segments"),
  snapshotDuration: document.querySelector("#snapshot-duration"),
};

function formatTime(seconds) {
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const secs = seconds % 60;
  return [hours, minutes, secs].map((part) => String(part).padStart(2, "0")).join(":");
}

function sourceLabel() {
  return snapshot.source === "both" ? "microphone + system" : "microphone";
}

function requestedTrackCount() {
  return snapshot.source === "both" ? 2 : 1;
}

function updateTimer() {
  clearInterval(timer);
  if (snapshot.state !== "recording" && snapshot.state !== "degraded") return;

  timer = setInterval(() => {
    snapshot.elapsedSeconds += 1;
    elements.elapsed.textContent = formatTime(snapshot.elapsedSeconds);
  }, 1000);
}

function createStateButtons() {
  stateOrder.forEach((state) => {
    const button = document.createElement("button");
    button.type = "button";
    button.dataset.state = state;
    button.textContent = `${stateDefinitions[state].label} · ${state}`;
    button.addEventListener("click", () => applyState(state, { simulated: true }));
    elements.stateList.append(button);
  });
}

function applyState(state, options = {}) {
  const previousState = snapshot.state;
  snapshot.state = state;
  snapshot.alert = options.alert || stateDefinitions[state].alert || null;

  if (state === "idle") {
    snapshot.elapsedSeconds = 0;
    snapshot.segmentIndex = null;
    snapshot.segmentsSaved = 0;
    snapshot.lastSaved = null;
    snapshot.activeTracks = 0;
  }

  if (state === "preparing") snapshot.activeTracks = 0;

  if (state === "recording") {
    snapshot.segmentIndex ??= 0;
    snapshot.activeTracks = requestedTrackCount();
  }

  if (state === "paused") snapshot.activeTracks = 0;

  if (state === "degraded") {
    snapshot.elapsedSeconds = Math.max(snapshot.elapsedSeconds, 738);
    snapshot.segmentIndex = 1;
    snapshot.segmentsSaved = Math.max(snapshot.segmentsSaved, 1);
    snapshot.lastSaved = "14:32:08";
    snapshot.activeTracks = 1;
  }

  if (state === "stopping") {
    snapshot.segmentIndex ??= 1;
    snapshot.segmentsSaved = Math.max(snapshot.segmentsSaved, 1);
    snapshot.activeTracks = 0;
  }

  if (state === "stopped") {
    snapshot.elapsedSeconds = Math.max(snapshot.elapsedSeconds, 1830);
    snapshot.segmentIndex = 3;
    snapshot.segmentsSaved = Math.max(snapshot.segmentsSaved, 4);
    snapshot.lastSaved = "14:44:22";
    snapshot.activeTracks = 0;
  }

  if (state === "failed") {
    snapshot.elapsedSeconds = Math.max(snapshot.elapsedSeconds, 1264);
    snapshot.segmentIndex = 2;
    snapshot.segmentsSaved = Math.max(snapshot.segmentsSaved, 2);
    snapshot.lastSaved = "14:42:08";
    snapshot.activeTracks = 0;
  }

  render(previousState);
}

function render() {
  const definition = stateDefinitions[snapshot.state];
  const deviceMissing = snapshot.device === "none";
  const deviceUnavailable = deviceMissing || snapshot.state === "degraded";
  const isActive = recordingStates.has(snapshot.state);
  const isLocked = lockedStates.has(snapshot.state);
  const canStart = snapshot.state === "idle" && !deviceMissing;

  elements.orb.className = `status-orb ${snapshot.state}`;
  elements.kicker.textContent = definition.kicker;
  elements.title.textContent = definition.title;
  elements.description.textContent = definition.description;
  elements.elapsed.textContent = formatTime(snapshot.elapsedSeconds);
  elements.hint.textContent = deviceMissing && snapshot.state === "idle"
    ? "没有可用的麦克风，选择设备后才能开始录音。"
    : definition.hint;

  elements.primary.classList.toggle("hidden", isActive || snapshot.state === "stopping" || snapshot.state === "stopped" || snapshot.state === "failed");
  elements.primary.disabled = snapshot.state === "idle" && !canStart;
  elements.primaryLabel.textContent = snapshot.state === "preparing" ? "取消准备" : snapshot.state === "stopped" || snapshot.state === "failed" ? "开始新录音" : "开始录音";
  elements.primaryIcon.textContent = snapshot.state === "preparing" ? "×" : "●";

  elements.secondary.classList.toggle("hidden", !isActive);
  elements.stop.classList.toggle("hidden", !isActive && snapshot.state !== "failed");
  elements.stop.disabled = false;
  elements.stop.innerHTML = snapshot.state === "failed"
    ? '<span aria-hidden="true">■</span> 停止并保留'
    : '<span aria-hidden="true">■</span> 停止并保存';

  if (snapshot.state === "paused") {
    elements.secondary.textContent = "▶ 继续录音";
  } else if (snapshot.state === "degraded") {
    elements.secondary.textContent = "继续可用音轨";
  } else {
    elements.secondary.textContent = "Ⅱ 暂停录音";
  }

  elements.sources.forEach((source) => {
    source.disabled = snapshot.state !== "idle";
    source.checked = source.value === snapshot.source;
  });
  elements.device.disabled = snapshot.state !== "idle";
  elements.device.value = snapshot.device;
  elements.segmentDuration.disabled = snapshot.state !== "idle";
  elements.segmentDuration.value = String(snapshot.segmentMinutes);
  elements.sourceFieldset.disabled = snapshot.state !== "idle";
  elements.headerSegmentDuration.textContent = `每 ${snapshot.segmentMinutes} 分钟安全保存`;
  elements.formatSummary.innerHTML = snapshot.source === "both"
    ? "<i></i> WAV · PCM 16-bit · 48 kHz · 原始双轨 + mixed-preview"
    : "<i></i> WAV · PCM 16-bit · 48 kHz · 麦克风单声道";

  elements.deviceStatus.className = `availability ${deviceUnavailable ? "unavailable" : "available"}`;
  elements.deviceStatus.innerHTML = `<i></i>${deviceUnavailable ? "不可用" : "可用"}`;

  renderAlert();
  renderSaveStatus();
  renderSnapshot();
  updateTimer();

  elements.stateList.querySelectorAll("button").forEach((button) => {
    button.classList.toggle("active", button.dataset.state === snapshot.state);
  });

  if (isLocked && snapshot.state !== "failed") elements.stop.disabled = true;
}

function renderAlert() {
  elements.alert.classList.toggle("hidden", !snapshot.alert);
  if (!snapshot.alert) return;
  elements.alert.className = `alert ${snapshot.alert.level === "warning" ? "warning" : ""}`;
  elements.alertTitle.textContent = snapshot.alert.title;
  elements.alertBody.textContent = snapshot.alert.body;
  elements.alertPreserved.textContent = snapshot.alert.preserved;
}

function renderSaveStatus() {
  const hasSaved = snapshot.segmentsSaved > 0;
  const state = snapshot.state;

  elements.segmentIndex.textContent = snapshot.segmentIndex === null ? "—" : String(snapshot.segmentIndex);
  elements.segmentCount.textContent = String(snapshot.segmentsSaved);
  elements.lastSaved.textContent = snapshot.lastSaved || "—";
  elements.saveBadge.textContent = hasSaved ? `${snapshot.segmentsSaved} 个片段可读取` : "尚无片段";

  if (state === "recording" || state === "degraded") {
    elements.saveSummary.textContent = hasSaved ? "已保存片段安全，正在写入当前片段" : "正在写入第一个片段";
  } else if (state === "paused") {
    elements.saveSummary.textContent = "写入已暂停，已有内容保持安全";
  } else if (state === "stopping") {
    elements.saveSummary.textContent = "正在关闭并提交最后一个片段";
  } else if (state === "stopped") {
    elements.saveSummary.textContent = "所有录音片段已安全保存";
  } else if (state === "failed") {
    elements.saveSummary.textContent = "此前片段已保留，当前片段需检查";
    elements.saveBadge.textContent = "2 个片段已保留";
  } else {
    elements.saveSummary.textContent = "等待开始录音";
  }
}

function renderSnapshot() {
  elements.snapshotTime.textContent = new Date().toLocaleTimeString("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
  elements.snapshotState.textContent = snapshot.state;
  elements.snapshotSource.textContent = sourceLabel();
  elements.snapshotTracks.textContent = `${snapshot.activeTracks} / ${requestedTrackCount()}`;
  elements.snapshotSegments.textContent = String(snapshot.segmentsSaved);
  elements.snapshotDuration.textContent = String(snapshot.segmentMinutes);
}

function startFlow() {
  if (snapshot.state === "preparing") {
    applyState("idle");
    return;
  }
  if (snapshot.device === "none") return;
  applyState("preparing");
  setTimeout(() => {
    if (snapshot.state === "preparing") applyState("recording");
  }, 900);
}

function pauseOrResume() {
  if (snapshot.state === "recording") applyState("paused");
  else if (snapshot.state === "paused" || snapshot.state === "degraded") applyState("recording");
}

function openStopDialog() {
  if (snapshot.state === "failed") {
    applyState("stopping");
    setTimeout(() => {
      if (snapshot.state === "stopping") applyState("stopped");
    }, 1100);
    return;
  }
  if (!recordingStates.has(snapshot.state)) return;
  elements.dialog.classList.remove("hidden");
  elements.dialogCancel.focus();
}

function closeStopDialog() {
  elements.dialog.classList.add("hidden");
}

function confirmStop() {
  closeStopDialog();
  applyState("stopping");
  setTimeout(() => {
    if (snapshot.state === "stopping") applyState("stopped");
  }, 1100);
}

function applyScenario(scenario) {
  if (scenario === "permission") {
    snapshot.source = "both";
    applyState("failed", {
      alert: {
        level: "error",
        title: "屏幕与系统音频录制权限未授予",
        body: "双源录音尚未开始。请前往系统设置授权，修改后可能需要重新启动应用。",
        preserved: "本次未写入任何音频，也没有内容丢失。",
      },
    });
  } else if (scenario === "device") {
    snapshot.source = "both";
    applyState("degraded");
  } else if (scenario === "sleep") {
    applyState("failed", {
      alert: {
        level: "error",
        title: "电脑睡眠已结束当前录音会话",
        body: "不会静默继续录音。请检查已提交片段，并开始一个新的录音会话。",
        preserved: "睡眠前已安全提交的片段仍保留；活动片段需要恢复检查。",
      },
    });
  } else if (scenario === "silence") {
    snapshot.source = "both";
    applyState("recording", {
      alert: {
        level: "warning",
        title: "当前没有检测到电脑声音",
        body: "系统声音轨仍在正常写入静音样本，这不代表录音程序故障。",
        preserved: "麦克风轨和此前片段继续保留，无需切换状态。",
      },
    });
  } else {
    applyState("failed");
  }
}

function reset() {
  snapshot = {
    state: "idle",
    elapsedSeconds: 0,
    source: "microphone",
    device: "macbook",
    segmentMinutes: 10,
    segmentIndex: null,
    segmentsSaved: 0,
    lastSaved: null,
    activeTracks: 0,
    alert: null,
  };
  closeStopDialog();
  render();
}

elements.primary.addEventListener("click", startFlow);
elements.secondary.addEventListener("click", pauseOrResume);
elements.stop.addEventListener("click", openStopDialog);
elements.dialogCancel.addEventListener("click", closeStopDialog);
elements.dialogConfirm.addEventListener("click", confirmStop);
elements.reset.addEventListener("click", reset);

elements.dialog.addEventListener("click", (event) => {
  if (event.target === elements.dialog) closeStopDialog();
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") closeStopDialog();
});

elements.sources.forEach((source) => {
  source.addEventListener("change", (event) => {
    snapshot.source = event.target.value;
    render();
  });
});

elements.device.addEventListener("change", (event) => {
  snapshot.device = event.target.value;
  render();
});

elements.segmentDuration.addEventListener("change", (event) => {
  snapshot.segmentMinutes = Number(event.target.value);
  render();
});

document.querySelectorAll("[data-scenario]").forEach((button) => {
  button.addEventListener("click", () => applyScenario(button.dataset.scenario));
});

createStateButtons();
render();
