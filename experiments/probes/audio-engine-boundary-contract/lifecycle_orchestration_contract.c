#include "lifecycle_orchestration_contract.h"

#include <string.h>

static bool mm_source_succeeded(
    MMLifecycleReport report,
    MMAudioEngineSourceRole role,
    MMAudioEngineLifecycleState expected
) {
    for (size_t index = 0; index < report.source_count; index++) {
        if (report.sources[index].source_role == role) {
            return report.sources[index].state == expected;
        }
    }
    return false;
}

static void mm_stop_source(MMFakeBackendCounters *calls, MMAudioEngineSourceRole role) {
    if (role == MM_ENGINE_SOURCE_MICROPHONE) {
        calls->microphone_stop_calls++;
    } else if (role == MM_ENGINE_SOURCE_SYSTEM) {
        calls->system_stop_calls++;
    }
}

static void mm_emergency_stop_all(MMFakeBackendCounters *calls) {
    mm_stop_source(calls, MM_ENGINE_SOURCE_MICROPHONE);
    mm_stop_source(calls, MM_ENGINE_SOURCE_SYSTEM);
}

MMOrchestrationResult mm_orchestrate_dual_source_operation(
    MMOrchestrationOperation operation,
    MMLifecycleReport backend_report,
    bool persistence_transition_succeeded
) {
    MMOrchestrationResult result;
    memset(&result, 0, sizeof(result));
    result.final_state = MM_ORCHESTRATION_FINAL_FAILED;
    result.recovery_fact_required = true;

    if (operation == MM_ORCHESTRATION_START) {
        bool microphone_started = mm_source_succeeded(
            backend_report,
            MM_ENGINE_SOURCE_MICROPHONE,
            MM_ENGINE_LIFECYCLE_STARTED
        );
        bool system_started = mm_source_succeeded(
            backend_report,
            MM_ENGINE_SOURCE_SYSTEM,
            MM_ENGINE_LIFECYCLE_STARTED
        );
        if (!microphone_started || !system_started || !persistence_transition_succeeded) {
            if (microphone_started) {
                mm_stop_source(&result.calls, MM_ENGINE_SOURCE_MICROPHONE);
            }
            if (system_started) {
                mm_stop_source(&result.calls, MM_ENGINE_SOURCE_SYSTEM);
            }
            result.physical_sources_may_still_run =
                result.calls.microphone_stop_calls + result.calls.system_stop_calls > 0;
            result.stable_reason_code = !microphone_started || !system_started
                ? "dual_source_start_partial_compensation"
                : "start_persistence_failed_compensation";
            return result;
        }
        result.final_state = MM_ORCHESTRATION_FINAL_RECORDING;
        result.recovery_fact_required = false;
        result.stable_reason_code = "dual_source_start_committed";
        return result;
    }

    if (operation == MM_ORCHESTRATION_PAUSE || operation == MM_ORCHESTRATION_RESUME) {
        MMAudioEngineLifecycleState expected = operation == MM_ORCHESTRATION_PAUSE
            ? MM_ENGINE_LIFECYCLE_PAUSED
            : MM_ENGINE_LIFECYCLE_STARTED;
        bool backend_succeeded =
            mm_source_succeeded(backend_report, MM_ENGINE_SOURCE_MICROPHONE, expected)
            && mm_source_succeeded(backend_report, MM_ENGINE_SOURCE_SYSTEM, expected);
        if (!backend_succeeded || !persistence_transition_succeeded) {
            mm_emergency_stop_all(&result.calls);
            result.physical_sources_may_still_run = true;
            result.stable_reason_code = operation == MM_ORCHESTRATION_PAUSE
                ? "pause_state_split_emergency_stop"
                : "resume_state_split_emergency_stop";
            return result;
        }
        result.final_state = operation == MM_ORCHESTRATION_PAUSE
            ? MM_ORCHESTRATION_FINAL_PAUSED
            : MM_ORCHESTRATION_FINAL_RECORDING;
        result.recovery_fact_required = false;
        result.stable_reason_code = operation == MM_ORCHESTRATION_PAUSE
            ? "dual_source_pause_committed"
            : "dual_source_resume_committed";
        return result;
    }

    if (!persistence_transition_succeeded) {
        mm_emergency_stop_all(&result.calls);
        result.physical_sources_may_still_run = true;
        result.stable_reason_code = "stopping_transition_failed_emergency_stop";
        return result;
    }

    if (backend_report.all_requested_sources_succeeded) {
        result.final_state = MM_ORCHESTRATION_FINAL_STOPPED;
        result.physical_sources_may_still_run = false;
        result.recovery_fact_required = false;
        result.stable_reason_code = "dual_source_stop_committed";
        return result;
    }

    result.physical_sources_may_still_run = true;
    result.stable_reason_code = "dual_source_stop_partial_failure";
    return result;
}
