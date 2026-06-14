#include "lifecycle_orchestration_contract.h"

#include <assert.h>
#include <string.h>

static MMLifecycleReport report(
    MMAudioEngineLifecycleState microphone,
    MMAudioEngineLifecycleState system,
    MMAudioEngineLifecycleState expected
) {
    return mm_build_dual_source_state_report(microphone, system, expected);
}

int main(void) {
    MMOrchestrationResult partial_start = mm_orchestrate_dual_source_operation(
        MM_ORCHESTRATION_START,
        report(
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_FAILED,
            MM_ENGINE_LIFECYCLE_STARTED
        ),
        true
    );
    assert(partial_start.final_state == MM_ORCHESTRATION_FINAL_FAILED);
    assert(partial_start.calls.microphone_stop_calls == 1);
    assert(partial_start.calls.system_stop_calls == 0);
    assert(partial_start.recovery_fact_required);

    MMOrchestrationResult start_persistence_failure = mm_orchestrate_dual_source_operation(
        MM_ORCHESTRATION_START,
        report(
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_STARTED
        ),
        false
    );
    assert(start_persistence_failure.calls.microphone_stop_calls == 1);
    assert(start_persistence_failure.calls.system_stop_calls == 1);
    assert(strcmp(
        start_persistence_failure.stable_reason_code,
        "start_persistence_failed_compensation"
    ) == 0);

    MMOrchestrationResult partial_pause = mm_orchestrate_dual_source_operation(
        MM_ORCHESTRATION_PAUSE,
        report(
            MM_ENGINE_LIFECYCLE_PAUSED,
            MM_ENGINE_LIFECYCLE_FAILED,
            MM_ENGINE_LIFECYCLE_PAUSED
        ),
        true
    );
    assert(partial_pause.final_state == MM_ORCHESTRATION_FINAL_FAILED);
    assert(partial_pause.calls.microphone_stop_calls == 1);
    assert(partial_pause.calls.system_stop_calls == 1);

    MMOrchestrationResult resume_persistence_failure = mm_orchestrate_dual_source_operation(
        MM_ORCHESTRATION_RESUME,
        report(
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_STARTED
        ),
        false
    );
    assert(resume_persistence_failure.final_state == MM_ORCHESTRATION_FINAL_FAILED);
    assert(resume_persistence_failure.calls.microphone_stop_calls == 1);
    assert(resume_persistence_failure.calls.system_stop_calls == 1);

    MMOrchestrationResult stopping_transition_failure = mm_orchestrate_dual_source_operation(
        MM_ORCHESTRATION_STOP,
        report(
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_STARTED,
            MM_ENGINE_LIFECYCLE_STARTED
        ),
        false
    );
    assert(stopping_transition_failure.final_state == MM_ORCHESTRATION_FINAL_FAILED);
    assert(stopping_transition_failure.calls.microphone_stop_calls == 1);
    assert(stopping_transition_failure.calls.system_stop_calls == 1);
    assert(stopping_transition_failure.recovery_fact_required);
    assert(strcmp(
        stopping_transition_failure.stable_reason_code,
        "stopping_transition_failed_emergency_stop"
    ) == 0);

    MMOrchestrationResult successful_stop = mm_orchestrate_dual_source_operation(
        MM_ORCHESTRATION_STOP,
        report(
            MM_ENGINE_LIFECYCLE_STOPPED,
            MM_ENGINE_LIFECYCLE_STOPPED,
            MM_ENGINE_LIFECYCLE_STOPPED
        ),
        true
    );
    assert(successful_stop.final_state == MM_ORCHESTRATION_FINAL_STOPPED);
    assert(!successful_stop.physical_sources_may_still_run);
    assert(!successful_stop.recovery_fact_required);

    return 0;
}
