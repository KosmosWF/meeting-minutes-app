#ifndef WASAPI_AUDIO_CONTRACT_H
#define WASAPI_AUDIO_CONTRACT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MM_WINDOWS_AUDIO_CONTRACT_ABI_VERSION 1
#define MM_WINDOWS_MIN_BUILD 22000
#define MM_TARGET_SAMPLE_RATE_HZ 48000
#define MM_SYNC_MAX_ABSOLUTE_OFFSET_MS 200
#define MM_SYNC_MAX_ADDED_DRIFT_MS 100
#define MM_MAX_UNEXPECTED_SILENCE_MS 250

typedef enum MMWAudioSourceRole {
    MMW_AUDIO_SOURCE_MICROPHONE = 0,
    MMW_AUDIO_SOURCE_SYSTEM_LOOPBACK = 1
} MMWAudioSourceRole;

typedef enum MMWPermissionObservation {
    MMW_PERMISSION_GRANTED = 0,
    MMW_PERMISSION_DENIED = 1,
    MMW_PERMISSION_NOT_DETERMINED = 2,
    MMW_PERMISSION_RESTRICTED = 3,
    MMW_PERMISSION_UNAVAILABLE = 4,
    MMW_PERMISSION_NOT_APPLICABLE = 5,
    MMW_PERMISSION_UNKNOWN = 6
} MMWPermissionObservation;

typedef struct MMWPermissionObservationDto {
    MMWPermissionObservation state;
    bool can_request_from_app;
    bool may_require_app_restart;
    const char *stable_reason_code;
} MMWPermissionObservationDto;

typedef enum MMWAudioSampleFormat {
    MMW_AUDIO_SAMPLE_FORMAT_UNKNOWN = 0,
    MMW_AUDIO_SAMPLE_FORMAT_FLOAT32 = 1,
    MMW_AUDIO_SAMPLE_FORMAT_SIGNED_INT16 = 2,
    MMW_AUDIO_SAMPLE_FORMAT_SIGNED_INT32 = 3
} MMWAudioSampleFormat;

typedef enum MMWAudioPacketFlags {
    MMW_AUDIO_PACKET_FLAG_NONE = 0,
    MMW_AUDIO_PACKET_FLAG_SILENT = 1 << 0,
    MMW_AUDIO_PACKET_FLAG_DISCONTINUITY = 1 << 1,
    MMW_AUDIO_PACKET_FLAG_TIMESTAMP_ERROR = 1 << 2,
    MMW_AUDIO_PACKET_FLAG_FORMAT_CHANGED = 1 << 3
} MMWAudioPacketFlags;

typedef enum MMWBackendEventKind {
    MMW_BACKEND_EVENT_DEFAULT_DEVICE_CHANGED = 0,
    MMW_BACKEND_EVENT_DEVICE_ADDED = 1,
    MMW_BACKEND_EVENT_DEVICE_REMOVED = 2,
    MMW_BACKEND_EVENT_DEVICE_STATE_CHANGED = 3,
    MMW_BACKEND_EVENT_PROPERTY_CHANGED = 4,
    MMW_BACKEND_EVENT_SOURCE_INTERRUPTED = 5,
    MMW_BACKEND_EVENT_FORMAT_CHANGED = 6,
    MMW_BACKEND_EVENT_PACKET_GAP = 7,
    MMW_BACKEND_EVENT_STREAM_STOPPED = 8,
    MMW_BACKEND_EVENT_PERMISSION_CHANGED = 9,
    MMW_BACKEND_EVENT_QUEUE_OVERFLOW = 10
} MMWBackendEventKind;

typedef struct MMWAudioFormatDto {
    double sample_rate_hz;
    uint32_t channel_count;
    uint32_t bits_per_channel;
    uint32_t bytes_per_frame;
    uint32_t channel_mask;
    MMWAudioSampleFormat sample_format;
    bool interleaved;
} MMWAudioFormatDto;

typedef struct MMWAudioBufferPlaneDto {
    const void *data;
    size_t data_length;
    uint32_t channel_count;
} MMWAudioBufferPlaneDto;

typedef struct MMWAudioPacketDto {
    MMWAudioSourceRole source_role;
    uint64_t device_position_frames;
    uint64_t qpc_position_100ns;
    uint64_t monotonic_sequence_number;
    uint64_t frame_count;
    uint32_t flags;
    MMWAudioFormatDto format;
    const MMWAudioBufferPlaneDto *buffers;
    size_t buffer_count;
} MMWAudioPacketDto;

typedef struct MMWBackendEventDto {
    MMWBackendEventKind kind;
    MMWAudioSourceRole source_role;
    uint64_t qpc_position_100ns;
    const char *stable_reason_code;
    const char *device_stable_id_utf8;
    bool retryable;
    bool source_can_continue;
} MMWBackendEventDto;

typedef struct MMWStartPreflightDto {
    bool microphone_api_available;
    bool loopback_api_available;
    MMWPermissionObservationDto microphone_permission;
    MMWPermissionObservationDto loopback_permission;
    bool microphone_device_available;
    bool render_device_available;
} MMWStartPreflightDto;

typedef enum MMWSourceLifecycleState {
    MMW_SOURCE_NOT_REQUESTED = 0,
    MMW_SOURCE_READY = 1,
    MMW_SOURCE_STARTED = 2,
    MMW_SOURCE_PAUSED = 3,
    MMW_SOURCE_STOPPED = 4,
    MMW_SOURCE_FAILED = 5
} MMWSourceLifecycleState;

typedef struct MMWSourceLifecycleResultDto {
    MMWAudioSourceRole source_role;
    MMWSourceLifecycleState state;
    const char *stable_reason_code;
    bool retryable;
    uint64_t last_device_position_frames;
    uint64_t last_qpc_position_100ns;
} MMWSourceLifecycleResultDto;

typedef struct MMWLifecycleReportDto {
    const MMWSourceLifecycleResultDto *sources;
    size_t source_count;
    bool all_requested_sources_succeeded;
} MMWLifecycleReportDto;

typedef struct MMWSyncAcceptanceDto {
    uint32_t max_absolute_offset_ms;
    uint32_t max_added_drift_ms;
    uint32_t max_unexpected_silence_ms;
    uint32_t checkpoints_minutes[3];
} MMWSyncAcceptanceDto;

typedef void (*MMWAudioPacketCallback)(const MMWAudioPacketDto *packet, void *context);
typedef void (*MMWBackendEventCallback)(const MMWBackendEventDto *event, void *context);

typedef struct MMWAudioCallbacks {
    MMWAudioPacketCallback on_packet;
    MMWBackendEventCallback on_event;
    void *context;
} MMWAudioCallbacks;

uint32_t mm_windows_audio_contract_abi_version(void);
MMWSyncAcceptanceDto mm_windows_sync_acceptance(void);

#ifdef __cplusplus
}
#endif

#endif
