#ifndef AUDIO_ENGINE_BOUNDARY_CONTRACT_H
#define AUDIO_ENGINE_BOUNDARY_CONTRACT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define MM_AUDIO_ENGINE_BOUNDARY_ABI_VERSION 1
#define MM_AUDIO_ENGINE_MAX_PLANES 4
#define MM_AUDIO_ENGINE_MAX_PLANE_BYTES 64
#define MM_AUDIO_ENGINE_QUEUE_CAPACITY 2

typedef enum MMAudioEngineSourceRole {
    MM_ENGINE_SOURCE_MICROPHONE = 0,
    MM_ENGINE_SOURCE_SYSTEM = 1
} MMAudioEngineSourceRole;

typedef enum MMAudioEngineEventKind {
    MM_ENGINE_EVENT_PACKET_GAP = 0,
    MM_ENGINE_EVENT_QUEUE_OVERFLOW = 1,
    MM_ENGINE_EVENT_SOURCE_STOPPED = 2
} MMAudioEngineEventKind;

typedef enum MMAudioEngineLifecycleState {
    MM_ENGINE_LIFECYCLE_NOT_REQUESTED = 0,
    MM_ENGINE_LIFECYCLE_STARTED = 1,
    MM_ENGINE_LIFECYCLE_PAUSED = 2,
    MM_ENGINE_LIFECYCLE_STOPPED = 3,
    MM_ENGINE_LIFECYCLE_FAILED = 4
} MMAudioEngineLifecycleState;

typedef struct MMBorrowedAudioPlane {
    const void *data;
    size_t data_length;
    uint32_t channel_count;
} MMBorrowedAudioPlane;

typedef struct MMBorrowedAudioFrame {
    MMAudioEngineSourceRole source_role;
    uint64_t source_timestamp;
    uint64_t monotonic_time;
    uint64_t sequence_number;
    uint64_t frame_count;
    const MMBorrowedAudioPlane *planes;
    size_t plane_count;
} MMBorrowedAudioFrame;

typedef struct MMOwnedAudioPlane {
    uint8_t data[MM_AUDIO_ENGINE_MAX_PLANE_BYTES];
    size_t data_length;
    uint32_t channel_count;
} MMOwnedAudioPlane;

typedef struct MMOwnedAudioFrame {
    MMAudioEngineSourceRole source_role;
    uint64_t source_timestamp;
    uint64_t monotonic_time;
    uint64_t sequence_number;
    uint64_t frame_count;
    MMOwnedAudioPlane planes[MM_AUDIO_ENGINE_MAX_PLANES];
    size_t plane_count;
} MMOwnedAudioFrame;

typedef struct MMAudioEngineEvent {
    MMAudioEngineEventKind kind;
    MMAudioEngineSourceRole source_role;
    uint64_t monotonic_time;
    uint64_t count;
    const char *stable_reason_code;
} MMAudioEngineEvent;

typedef struct MMFrameSink {
    MMOwnedAudioFrame frames[MM_AUDIO_ENGINE_QUEUE_CAPACITY];
    size_t count;
    uint64_t accepted_count[2];
    uint64_t dropped_count[2];
    uint64_t last_source_timestamp[2];
    uint64_t last_monotonic_time[2];
    MMAudioEngineEvent last_event;
    bool has_event;
} MMFrameSink;

typedef struct MMSourceLifecycleResult {
    MMAudioEngineSourceRole source_role;
    MMAudioEngineLifecycleState state;
    bool drain_completed;
    uint64_t accepted_frame_count;
    uint64_t dropped_frame_count;
    uint64_t last_source_timestamp;
    uint64_t last_monotonic_time;
    const char *stable_reason_code;
} MMSourceLifecycleResult;

typedef struct MMLifecycleReport {
    MMSourceLifecycleResult sources[2];
    size_t source_count;
    bool all_requested_sources_succeeded;
} MMLifecycleReport;

bool mm_frame_sink_try_push(MMFrameSink *sink, const MMBorrowedAudioFrame *frame);
bool mm_frame_sink_try_pop(MMFrameSink *sink, MMOwnedAudioFrame *frame);
bool mm_frame_sink_report_packet_gap(
    MMFrameSink *sink,
    MMAudioEngineSourceRole source_role,
    uint64_t monotonic_time,
    uint64_t missing_packet_count
);
MMLifecycleReport mm_build_dual_source_state_report(
    MMAudioEngineLifecycleState microphone_state,
    MMAudioEngineLifecycleState system_state,
    MMAudioEngineLifecycleState required_success_state
);
MMLifecycleReport mm_build_dual_source_stop_report(
    const MMFrameSink *sink,
    bool microphone_drain_completed,
    bool system_drain_completed
);

#endif
