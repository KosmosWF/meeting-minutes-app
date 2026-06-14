import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const page = await readFile(new URL("../pages/RecordingPage.tsx", import.meta.url), "utf8");
const contract = await readFile(new URL("../features/recording/uiContract.ts", import.meta.url), "utf8");
const client = await readFile(new URL("../app/tauriClient.ts", import.meta.url), "utf8");

const expectations = {
  preparing: ["状态可观察", "尚未计时", "均锁定"],
  stopping: ["所有控制锁定", "重复停止幂等", "stopped 或 failed"],
  degraded: ["活动/失效轨道", "已保留数据", "恢复动作"],
  failed: ["结构化错误码", "已保留数据", "恢复动作"],
};

for (const [status, phrases] of Object.entries(expectations)) {
  assert.match(contract, new RegExp(`status: "${status}"`));
  for (const phrase of phrases) assert.match(contract, new RegExp(phrase));
}

assert.match(page, /const displayedError = error \?\? snapshot\.persistentError \?\? null/);
assert.match(page, /role=\{displayedError \? "alert" : "note"\}/);
assert.match(page, /trackList\(displayedError\?\.affectedTracks \?\? snapshot\.failedTracks\)/);
assert.match(page, /displayedError\?\.preservedData \?\? snapshot\.preservedData/);
assert.match(page, /actionList\(displayedError\.recoveryActions\)/);
assert.match(page, /actionList\(snapshot\.recoveryActions\)/);
assert.match(page, /CONFIG_LOCKED_STATES\.includes\(snapshot\.status\)/);
assert.match(page, /const canStop = isActive/);
assert.match(page, /faultScenario === "dual_source_unavailable"/);
assert.match(page, /displayedError\?\.code === "mock_dual_source_unavailable"/);
assert.match(page, /disabled=\{!canClearFault\}/);
assert.match(page, /recordingClient\.simulateFault\(faultScenario\)/);
assert.match(page, /recordingClient\.simulateFault\("clear"\)/);
assert.match(page, /setRecentStateEvents/);
assert.match(page, /最近权威状态事件/);
assert.match(page, /本次原生状态事件已观察/);
assert.match(page, /等待原生状态事件/);
assert.match(client, /recording_simulate_fault/);

for (const scenario of ["degraded", "dual_source_unavailable", "permission_denied", "save_failure", "sleep_interrupted", "clear"]) {
  assert.match(page + client, new RegExp(`"${scenario}"`), `missing simulated scenario ${scenario}`);
}

console.log("simulated fault acceptance checks passed");
