#include "audio_engine_boundary_contract.h"

#include <string.h>

static bool mm_valid_role(MMAudioEngineSourceRole role) {
    return role == MM_ENGINE_SOURCE_MICROPHONE || role == MM_ENGINE_SOURCE_SYSTEM;
}

bool mm_frame_sink_try_push(MMFrameSink *sink, const MMBorrowedAudioFrame *frame) {
    if (sink == NULL || frame == NULL || !mm_valid_role(frame->source_role)) {
        return false;
    }
    if (frame->plane_count > MM_AUDIO_ENGINE_MAX_PLANES) {
        return false;
    }
    for (size_t index = 0; index < frame->plane_count; index++) {
        if (frame->planes == NULL
            || frame->planes[index].data == NULL
            || frame->planes[index].data_length > MM_AUDIO_ENGINE_MAX_PLANE_BYTES) {
            return false;
        }
    }

    size_t role_index = (size_t)frame->source_role;
    if (sink->count == MM_AUDIO_ENGINE_QUEUE_CAPACITY) {
        sink->dropped_count[role_index]++;
        sink->last_event.kind = MM_ENGINE_EVENT_QUEUE_OVERFLOW;
        sink->last_event.source_role = frame->source_role;
        sink->last_event.monotonic_time = frame->monotonic_time;
        sink->last_event.count = sink->dropped_count[role_index];
        sink->last_event.stable_reason_code = "frame_sink_queue_overflow";
        sink->has_event = true;
        return false;
    }

    MMOwnedAudioFrame *owned = &sink->frames[sink->count];
    memset(owned, 0, sizeof(*owned));
    owned->source_role = frame->source_role;
    owned->source_timestamp = frame->source_timestamp;
    owned->monotonic_time = frame->monotonic_time;
    owned->sequence_number = frame->sequence_number;
    owned->frame_count = frame->frame_count;
    owned->plane_count = frame->plane_count;
    for (size_t index = 0; index < frame->plane_count; index++) {
        owned->planes[index].data_length = frame->planes[index].data_length;
        owned->planes[index].channel_count = frame->planes[index].channel_count;
        memcpy(
            owned->planes[index].data,
            frame->planes[index].data,
            frame->planes[index].data_length
        );
    }
    sink->count++;
    sink->accepted_count[role_index] += frame->frame_count;
    sink->last_source_timestamp[role_index] = frame->source_timestamp;
    sink->last_monotonic_time[role_index] = frame->monotonic_time;
    return true;
}

bool mm_frame_sink_try_pop(MMFrameSink *sink, MMOwnedAudioFrame *frame) {
    if (sink == NULL || frame == NULL || sink->count == 0) {
        return false;
    }
    *frame = sink->frames[0];
    for (size_t index = 1; index < sink->count; index++) {
        sink->frames[index - 1] = sink->frames[index];
    }
    sink->count--;
    return true;
}

bool mm_frame_sink_report_packet_gap(
    MMFrameSink *sink,
    MMAudioEngineSourceRole source_role,
    uint64_t monotonic_time,
    uint64_t missing_packet_count
) {
    if (sink == NULL || !mm_valid_role(source_role) || missing_packet_count == 0) {
        return false;
    }
    sink->last_event.kind = MM_ENGINE_EVENT_PACKET_GAP;
    sink->last_event.source_role = source_role;
    sink->last_event.monotonic_time = monotonic_time;
    sink->last_event.count = missing_packet_count;
    sink->last_event.stable_reason_code = "source_packet_gap";
    sink->has_event = true;
    return true;
}

static MMSourceLifecycleResult mm_stop_result(
    const MMFrameSink *sink,
    MMAudioEngineSourceRole role,
    bool drain_completed
) {
    MMSourceLifecycleResult result;
    result.source_role = role;
    result.state = drain_completed ? MM_ENGINE_LIFECYCLE_STOPPED : MM_ENGINE_LIFECYCLE_FAILED;
    result.drain_completed = drain_completed;
    result.accepted_frame_count = sink->accepted_count[(size_t)role];
    result.dropped_frame_count = sink->dropped_count[(size_t)role];
    result.last_source_timestamp = sink->last_source_timestamp[(size_t)role];
    result.last_monotonic_time = sink->last_monotonic_time[(size_t)role];
    result.stable_reason_code = drain_completed ? "source_stopped_and_drained" : "source_drain_failed";
    return result;
}

MMLifecycleReport mm_build_dual_source_state_report(
    MMAudioEngineLifecycleState microphone_state,
    MMAudioEngineLifecycleState system_state,
    MMAudioEngineLifecycleState required_success_state
) {
    MMLifecycleReport report;
    memset(&report, 0, sizeof(report));
    report.source_count = 2;
    report.sources[0].source_role = MM_ENGINE_SOURCE_MICROPHONE;
    report.sources[0].state = microphone_state;
    report.sources[0].stable_reason_code =
        microphone_state == required_success_state ? "source_lifecycle_succeeded" : "source_lifecycle_failed";
    report.sources[1].source_role = MM_ENGINE_SOURCE_SYSTEM;
    report.sources[1].state = system_state;
    report.sources[1].stable_reason_code =
        system_state == required_success_state ? "source_lifecycle_succeeded" : "source_lifecycle_failed";
    report.all_requested_sources_succeeded =
        microphone_state == required_success_state && system_state == required_success_state;
    return report;
}

MMLifecycleReport mm_build_dual_source_stop_report(
    const MMFrameSink *sink,
    bool microphone_drain_completed,
    bool system_drain_completed
) {
    MMLifecycleReport report;
    memset(&report, 0, sizeof(report));
    if (sink == NULL) {
        return report;
    }
    report.source_count = 2;
    report.sources[0] = mm_stop_result(
        sink,
        MM_ENGINE_SOURCE_MICROPHONE,
        microphone_drain_completed
    );
    report.sources[1] = mm_stop_result(
        sink,
        MM_ENGINE_SOURCE_SYSTEM,
        system_drain_completed
    );
    report.all_requested_sources_succeeded =
        microphone_drain_completed && system_drain_completed;
    return report;
}
