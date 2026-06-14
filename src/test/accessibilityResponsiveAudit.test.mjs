import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";

const page = await readFile(new URL("../pages/RecordingPage.tsx", import.meta.url), "utf8");
const styles = await readFile(new URL("../styles.css", import.meta.url), "utf8");

const screenReaderContracts = [
  /role="status" aria-live="polite" aria-atomic="true"/,
  /<time className="timer" aria-label=\{`有效录音时长/,
  /role=\{displayedError \? "alert" : "note"\}/,
  /<fieldset disabled=\{configLocked\}>/,
  /<legend>录音来源<\/legend>/,
  /aria-label="录音操作"/,
  /aria-label="模拟故障注入"/,
  /aria-live="polite"/,
];

for (const contract of screenReaderContracts) assert.match(page, contract);

assert.match(styles, /button:focus-visible, select:focus-visible, input:focus-visible/);
assert.match(styles, /button \{ min-height: 43px/);
assert.match(styles, /@media \(max-width: 900px\) \{[\s\S]*?\.grid \{ grid-template-columns: 1fr; \}/);
assert.match(styles, /@media \(max-width: 620px\) \{[\s\S]*?\.status-card[\s\S]*?flex-direction: column/);
assert.match(styles, /@media \(max-width: 380px\) \{[\s\S]*?\.controls button[\s\S]*?width: 100%/);
assert.match(styles, /\.fault-table-wrap \{[^}]*max-width: 100%;[^}]*overflow-x: auto/);
assert.match(styles, /@media \(prefers-reduced-motion: reduce\)/);

assert.doesNotMatch(page, /aria-live="assertive"/);
assert.doesNotMatch(page, /aria-label=\{`有效录音时长[^}]*aria-live/);

console.log("accessibility and responsive static audit passed");
