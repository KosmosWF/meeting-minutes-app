import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const page = await readFile(new URL("../pages/RecordingPage.tsx", import.meta.url), "utf8");
const client = await readFile(new URL("../app/tauriClient.ts", import.meta.url), "utf8");
const types = await readFile(new URL("../types/recording.ts", import.meta.url), "utf8");

assert.match(client, /inspectRecoveryCandidates: \(\) =>[\s\S]*recording_recover/);
assert.match(types, /export interface RecoveryReport/);
for (const field of [
  "pendingSessions",
  "pendingSegments",
  "pendingFiles",
  "presentUnverifiedFiles",
  "missingFiles",
  "unsafeFiles",
  "inspectionFailedFiles",
  "fileInspectionPerformed",
  "fileVerificationPerformed",
]) {
  assert.match(types, new RegExp(`\\b${field}:`), `missing aggregate recovery field ${field}`);
}

assert.match(page, /只读恢复候选检查/);
assert.match(page, /检查待恢复候选/);
assert.match(page, /recordingClient\.inspectRecoveryCandidates\(\)/);
assert.match(page, /仅检查候选，不会标记 pending、写库、改名或删除文件/);
assert.match(page, /不代表音频完整性已验证或恢复完成/);
assert.match(page, /fileVerificationPerformed \? "是" : "否"/);
assert.match(page, /sanitizeMessage\(recoveryReport\.message\)/);
assert.doesNotMatch(client, /recording_(?:mark|delete|rename|complete|ready)/);
assert.doesNotMatch(page, /标记为已恢复|确认恢复完成|删除候选/);

console.log("read-only recovery UI contract checks passed");
