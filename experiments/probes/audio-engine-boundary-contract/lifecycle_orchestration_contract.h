#ifndef LIFECYCLE_ORCHESTRATION_CONTRACT_H
#define LIFECYCLE_ORCHESTRATION_CONTRACT_H

#include "audio_engine_boundary_contract.h"

#include <stdbool.h>
#include <stdint.h>

typedef enum MMOrchestrationOperation {
    MM_ORCHESTRATION_START = 0,
    MM_ORCHESTRATION_PAUSE = 1,
    MM_ORCHESTRATION_RESUME = 2,
    MM_ORCHESTRATION_STOP = 3
} MMOrchestrationOperation;

typedef enum MMOrchestrationFinalState {
    MM_ORCHESTRATION_FINAL_RECORDING = 0,
    MM_ORCHESTRATION_FINAL_PAUSED = 1,
    MM_ORCHESTRATION_FINAL_STOPPED = 2,
    MM_ORCHESTRATION_FINAL_FAILED = 3
} MMOrchestrationFinalState;

typedef struct MMFakeBackendCounters {
    uint32_t microphone_stop_calls;
    uint32_t system_stop_calls;
} MMFakeBackendCounters;

typedef struct MMOrchestrationResult {
    MMOrchestrationFinalState final_state;
    bool physical_sources_may_still_run;
    bool recovery_fact_required;
    MMFakeBackendCounters calls;
    const char *stable_reason_code;
} MMOrchestrationResult;

MMOrchestrationResult mm_orchestrate_dual_source_operation(
    MMOrchestrationOperation operation,
    MMLifecycleReport backend_report,
    bool persistence_transition_succeeded
);

#endif
