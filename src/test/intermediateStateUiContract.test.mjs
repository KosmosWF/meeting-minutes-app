import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const page = await readFile(new URL("../pages/RecordingPage.tsx", import.meta.url), "utf8");
const contract = await readFile(new URL("../features/recording/uiContract.ts", import.meta.url), "utf8");

const intermediateCards = {
  preparing: {
    label: "正在检查设备与权限",
    description: "尚未开始计时；保存目录、设备和权限必须全部通过。",
    recovery: "检查未通过时不会进入录音中状态。",
  },
  stopping: {
    label: "正在安全停止",
    description: "正在结束会话；停止期间不能重复开始。",
    recovery: "等待权威快照进入已停止或无法继续。",
  },
};

for (const [status, copy] of Object.entries(intermediateCards)) {
  const block = new RegExp(
    `${status}:\\s*\\{[\\s\\S]*?label: "${copy.label}"[\\s\\S]*?description: "${copy.description}"[\\s\\S]*?recovery: "${copy.recovery}"`,
  );
  assert.match(page, block, `${status} main-card copy must remain explicit and reviewable`);
}

assert.match(page, /<section className=\{`status-card status-\$\{snapshot\.status\}`\}/);
assert.match(page, /<span className=\{`state-dot status-\$\{snapshot\.status\}`\} aria-hidden="true"><\/span>录音状态/);
assert.match(page, /\{currentStatus\.label\}/);
assert.match(page, /\{currentStatus\.description\}/);
assert.match(page, /<time className="timer" aria-label=\{`有效录音时长/);
assert.match(page, /有效录音时长 · 暂停期间不计时/);

assert.match(contract, /CONFIG_LOCKED_STATES[^=]*=\s*\["preparing", "recording", "paused", "degraded", "stopping"\]/);
assert.match(contract, /ACTIVE_STATES[^=]*=\s*\["recording", "paused", "degraded"\]/);
assert.match(contract, /STARTABLE_STATES[^=]*=\s*\["idle", "stopped", "failed"\]/);
assert.match(page, /const configLocked = CONFIG_LOCKED_STATES\.includes\(snapshot\.status\)/);
assert.match(page, /const canPause = snapshot\.status === "recording" \|\| snapshot\.status === "degraded"/);
assert.match(page, /const canResume = snapshot\.status === "paused"/);
assert.match(page, /const canStop = isActive/);
assert.match(page, /<fieldset disabled=\{configLocked\}>/);
assert.match(page, /\{canStop \? \([\s\S]*?stop-action[\s\S]*?\) : \([\s\S]*?main-record-action primary" disabled=\{!canStart\}/);
assert.match(page, /secondary-action" disabled=\{!canPause\}/);
assert.match(page, /secondary-action" disabled=\{!canResume\}/);

for (const status of ["preparing", "stopping"]) {
  assert.match(contract, new RegExp(`status: "${status}"`));
}
assert.match(page, /item\.status === "preparing" \|\| item\.status === "stopping"[\s\S]*?"等待原生状态事件"/);

console.log("intermediate state static UI contract checks passed");
console.log("evidence boundary: frontend contract only; native Tauri frame-by-frame visual capture remains open");
