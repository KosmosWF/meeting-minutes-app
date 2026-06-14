import type { RecordingStatus } from "../../types/recording";

export const SEGMENT_OPTIONS = [5, 10, 15, 20, 30] as const;

export const ACTIVE_STATES: RecordingStatus[] = ["recording", "paused", "degraded"];
export const CONFIG_LOCKED_STATES: RecordingStatus[] = ["preparing", "recording", "paused", "degraded", "stopping"];
export const STARTABLE_STATES: RecordingStatus[] = ["idle", "stopped", "failed"];

export const simulatedFaultAcceptance = [
  {
    status: "preparing",
    scenario: "权限、设备与保存目录检查中",
    requiredEvidence: "状态可观察；尚未计时；配置、暂停、继续、停止和重复开始均锁定。",
  },
  {
    status: "stopping",
    scenario: "正在安全提交最后片段",
    requiredEvidence: "状态可观察；所有控制锁定；重复停止幂等；等待 stopped 或 failed 权威结果。",
  },
  {
    status: "degraded",
    scenario: "双源录音中单源失效",
    requiredEvidence: "点名活动/失效轨道、已保留数据和恢复动作；允许暂停或停止，不显示正常录音。",
  },
  {
    status: "failed",
    scenario: "权限、保存、睡眠或无法继续故障",
    requiredEvidence: "显示结构化错误码、原因、已保留数据和恢复动作；活动会话控制锁定。",
  },
] satisfies Array<{
  status: Extract<RecordingStatus, "preparing" | "stopping" | "degraded" | "failed">;
  scenario: string;
  requiredEvidence: string;
}>;
