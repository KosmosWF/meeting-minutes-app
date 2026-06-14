import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const page = await readFile(new URL("../pages/RecordingPage.tsx", import.meta.url), "utf8");
const styles = await readFile(new URL("../styles.css", import.meta.url), "utf8");
const types = await readFile(new URL("../types/recording.ts", import.meta.url), "utf8");
const uiContract = await readFile(new URL("../features/recording/uiContract.ts", import.meta.url), "utf8");

assert.match(uiContract, /SEGMENT_OPTIONS = \[5, 10, 15, 20, 30\]/);
assert.match(page, /useState<RecordingSourceMode>\("microphone_only"\)/);
assert.doesNotMatch(page, /type="number"/);
assert.match(page, /maskIdentifier\(snapshot\.sessionId\)/);
assert.doesNotMatch(page, /\{snapshot\.sessionId \?\?/);
assert.match(page, /recordingDirectory \? sanitizeMessage\(recordingDirectory\) : "权威快照暂未提供"/);
assert.match(page, /role="status" aria-live="polite" aria-atomic="true"/);
assert.match(page, /aria-label=\{`有效录音时长/);
assert.match(page, /aria-label="录音操作"/);
assert.match(page, /aria-label="模拟故障注入"/);
assert.match(page, /recentStateEvents\.join\(" → "\)/);
assert.match(page, /有效录音时长 · 暂停期间不计时/);
assert.match(page, /录音文件保存在本机/);
assert.doesNotMatch(page, /开始录音（模拟）/);
assert.match(page, /权威快照暂未提供/);
assert.match(page, /模拟故障验收映射/);
assert.match(page, /模拟故障注入/);
assert.match(page, /受影响轨道/);
assert.match(page, /已保留数据/);
assert.match(page, /恢复动作/);
assert.match(page, /trackList\(snapshot\.activeTracks\)/);
assert.match(page, /trackList\(snapshot\.failedTracks\)/);
assert.match(page, /parseAppError/);
assert.match(page, /tracks === undefined/);
assert.match(page, /actions === undefined/);
assert.doesNotMatch(page, /String\(cause\)/);

for (const state of ["idle", "preparing", "recording", "paused", "degraded", "stopping", "stopped", "failed"]) {
  assert.match(page, new RegExp(`\\b${state}:`), `missing UI contract for ${state}`);
}

assert.match(types, /currentSegmentIndex\?: number \| null/);
assert.match(types, /lastSavedAt\?: string \| null/);
assert.match(types, /activeTracks\?: RecordingTrackRole\[\]/);
assert.match(types, /failedTracks\?: RecordingTrackRole\[\]/);
assert.match(types, /preservedData\?: string \| null/);
assert.match(types, /recoveryActions\?: string\[\]/);
assert.match(types, /\| "dual_source_unavailable"/);
assert.match(uiContract, /CONFIG_LOCKED_STATES/);
for (const state of ["preparing", "stopping", "degraded", "failed"]) {
  assert.match(uiContract, new RegExp(`status: "${state}"`), `missing simulated fault acceptance for ${state}`);
}
assert.match(styles, /@media \(max-width: 620px\)/);
assert.match(styles, /@media \(max-width: 380px\)/);
assert.match(styles, /@media \(prefers-reduced-motion: reduce\)/);
assert.match(styles, /button:focus-visible/);
assert.match(styles, /\.fault-table-wrap \{[^}]*overflow-x: auto/);

console.log("recording UI contract checks passed");
