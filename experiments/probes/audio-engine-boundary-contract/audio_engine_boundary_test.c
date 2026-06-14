#include "audio_engine_boundary_contract.h"

#include <assert.h>
#include <string.h>

_Static_assert(MM_AUDIO_ENGINE_BOUNDARY_ABI_VERSION == 1, "Audio engine boundary ABI changed");

static MMBorrowedAudioFrame frame(
    MMAudioEngineSourceRole role,
    uint8_t *first,
    uint8_t *second,
    uint64_t timestamp,
    uint64_t sequence
) {
    static MMBorrowedAudioPlane planes[2];
    planes[0].data = first;
    planes[0].data_length = 4;
    planes[0].channel_count = 1;
    planes[1].data = second;
    planes[1].data_length = 4;
    planes[1].channel_count = 1;

    MMBorrowedAudioFrame value;
    value.source_role = role;
    value.source_timestamp = timestamp;
    value.monotonic_time = timestamp + 1000;
    value.sequence_number = sequence;
    value.frame_count = 2;
    value.planes = planes;
    value.plane_count = 2;
    return value;
}

int main(void) {
    MMFrameSink sink = {0};
    uint8_t microphone_left[4] = {1, 2, 3, 4};
    uint8_t microphone_right[4] = {5, 6, 7, 8};
    uint8_t system_left[4] = {9, 10, 11, 12};
    uint8_t system_right[4] = {13, 14, 15, 16};

    MMLifecycleReport partial_start = mm_build_dual_source_state_report(
        MM_ENGINE_LIFECYCLE_STARTED,
        MM_ENGINE_LIFECYCLE_FAILED,
        MM_ENGINE_LIFECYCLE_STARTED
    );
    assert(!partial_start.all_requested_sources_succeeded);
    assert(partial_start.sources[0].state == MM_ENGINE_LIFECYCLE_STARTED);
    assert(partial_start.sources[1].state == MM_ENGINE_LIFECYCLE_FAILED);

    MMLifecycleReport complete_start = mm_build_dual_source_state_report(
        MM_ENGINE_LIFECYCLE_STARTED,
        MM_ENGINE_LIFECYCLE_STARTED,
        MM_ENGINE_LIFECYCLE_STARTED
    );
    assert(complete_start.all_requested_sources_succeeded);

    MMBorrowedAudioFrame microphone = frame(
        MM_ENGINE_SOURCE_MICROPHONE,
        microphone_left,
        microphone_right,
        100,
        1
    );
    assert(mm_frame_sink_try_push(&sink, &microphone));
    microphone_left[0] = 99;
    microphone_right[0] = 99;
    assert(sink.frames[0].planes[0].data[0] == 1);
    assert(sink.frames[0].planes[1].data[0] == 5);

    MMBorrowedAudioFrame system = frame(
        MM_ENGINE_SOURCE_SYSTEM,
        system_left,
        system_right,
        200,
        2
    );
    assert(mm_frame_sink_try_push(&sink, &system));

    MMBorrowedAudioFrame overflow = frame(
        MM_ENGINE_SOURCE_SYSTEM,
        system_left,
        system_right,
        300,
        3
    );
    assert(!mm_frame_sink_try_push(&sink, &overflow));
    assert(sink.has_event);
    assert(sink.last_event.kind == MM_ENGINE_EVENT_QUEUE_OVERFLOW);
    assert(sink.last_event.source_role == MM_ENGINE_SOURCE_SYSTEM);
    assert(strcmp(sink.last_event.stable_reason_code, "frame_sink_queue_overflow") == 0);
    assert(sink.dropped_count[MM_ENGINE_SOURCE_SYSTEM] == 1);

    assert(mm_frame_sink_report_packet_gap(&sink, MM_ENGINE_SOURCE_MICROPHONE, 1400, 3));
    assert(sink.last_event.kind == MM_ENGINE_EVENT_PACKET_GAP);
    assert(sink.last_event.count == 3);
    assert(strcmp(sink.last_event.stable_reason_code, "source_packet_gap") == 0);
    assert(sink.dropped_count[MM_ENGINE_SOURCE_MICROPHONE] == 0);
    assert(sink.dropped_count[MM_ENGINE_SOURCE_SYSTEM] == 1);

    MMLifecycleReport partial_stop = mm_build_dual_source_stop_report(&sink, true, false);
    assert(partial_stop.source_count == 2);
    assert(!partial_stop.all_requested_sources_succeeded);
    assert(partial_stop.sources[0].state == MM_ENGINE_LIFECYCLE_STOPPED);
    assert(partial_stop.sources[0].drain_completed);
    assert(partial_stop.sources[1].state == MM_ENGINE_LIFECYCLE_FAILED);
    assert(!partial_stop.sources[1].drain_completed);
    assert(partial_stop.sources[1].dropped_frame_count == 1);
    assert(partial_stop.sources[1].last_source_timestamp == 200);

    MMLifecycleReport complete_stop = mm_build_dual_source_stop_report(&sink, true, true);
    assert(complete_stop.all_requested_sources_succeeded);
    assert(complete_stop.sources[0].accepted_frame_count == 2);
    assert(complete_stop.sources[1].accepted_frame_count == 2);

    MMOwnedAudioFrame popped;
    assert(mm_frame_sink_try_pop(&sink, &popped));
    assert(popped.source_role == MM_ENGINE_SOURCE_MICROPHONE);
    assert(popped.planes[0].data[0] == 1);
    assert(mm_frame_sink_try_pop(&sink, &popped));
    assert(popped.source_role == MM_ENGINE_SOURCE_SYSTEM);
    assert(!mm_frame_sink_try_pop(&sink, &popped));

    MMLifecycleReport drained_stop = mm_build_dual_source_stop_report(&sink, true, true);
    assert(drained_stop.all_requested_sources_succeeded);
    assert(drained_stop.sources[0].last_source_timestamp == 100);
    assert(drained_stop.sources[1].last_source_timestamp == 200);
    assert(drained_stop.sources[1].last_monotonic_time == 1200);

    return 0;
}
