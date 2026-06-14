#ifndef MACOS_AUDIO_CONTRACT_H
#define MACOS_AUDIO_CONTRACT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define MM_MACOS_MIN_VERSION_MAJOR 13
#define MM_MACOS_AUDIO_CONTRACT_ABI_VERSION 1
#define MM_TARGET_SAMPLE_RATE_HZ 48000
#define MM_DEFAULT_SEGMENT_MINUTES 10
#define MM_CUSTOM_SEGMENT_MINUTES 5
#define MM_SYNC_MAX_ABSOLUTE_OFFSET_MS 200
#define MM_SYNC_MAX_ADDED_DRIFT_MS 100
#define MM_MAX_UNEXPECTED_SILENCE_MS 250

typedef enum MMAudioPermissionState {
    MM_AUDIO_PERMISSION_GRANTED = 0,
    MM_AUDIO_PERMISSION_DENIED = 1,
    MM_AUDIO_PERMISSION_NOT_DETERMINED = 2,
    MM_AUDIO_PERMISSION_RESTRICTED = 3,
    MM_AUDIO_PERMISSION_UNAVAILABLE = 4
} MMAudioPermissionState;

typedef enum MMAudioTrackRole {
    MM_AUDIO_TRACK_MICROPHONE = 0,
    MM_AUDIO_TRACK_SYSTEM = 1
} MMAudioTrackRole;

typedef enum MMAudioSampleFormat {
    MM_AUDIO_SAMPLE_FORMAT_UNKNOWN = 0,
    MM_AUDIO_SAMPLE_FORMAT_FLOAT32 = 1,
    MM_AUDIO_SAMPLE_FORMAT_SIGNED_INT16 = 2,
    MM_AUDIO_SAMPLE_FORMAT_SIGNED_INT32 = 3
} MMAudioSampleFormat;

typedef struct MMAudioFormatDto {
    double sample_rate_hz;
    uint32_t channel_count;
    uint32_t bits_per_channel;
    uint32_t bytes_per_frame;
    uint32_t format_flags;
    MMAudioSampleFormat sample_format;
    bool interleaved;
} MMAudioFormatDto;

typedef enum MMAudioPacketFlags {
    MM_AUDIO_PACKET_FLAG_NONE = 0,
    MM_AUDIO_PACKET_FLAG_SILENT = 1 << 0,
    MM_AUDIO_PACKET_FLAG_DISCONTINUITY = 1 << 1,
    MM_AUDIO_PACKET_FLAG_FORMAT_CHANGED = 1 << 2
} MMAudioPacketFlags;

typedef struct MMAudioBufferPlaneDto {
    const void *data;
    size_t data_length;
    uint32_t channel_count;
} MMAudioBufferPlaneDto;

typedef struct MMAudioPacketDto {
    MMAudioTrackRole track_role;
    int64_t presentation_time_value;
    int32_t presentation_time_scale;
    uint64_t host_time;
    uint64_t frame_count;
    uint64_t sequence_number;
    uint32_t flags;
    MMAudioFormatDto format;
    const MMAudioBufferPlaneDto *buffers;
    size_t buffer_count;
} MMAudioPacketDto;

typedef struct MMSyncAcceptanceDto {
    uint32_t max_absolute_offset_ms;
    uint32_t max_added_drift_ms;
    uint32_t max_unexpected_silence_ms;
    uint32_t checkpoints_minutes[3];
} MMSyncAcceptanceDto;

typedef void (*MMAudioPacketCallback)(const MMAudioPacketDto *packet, void *context);
typedef void (*MMAudioErrorCallback)(
    MMAudioTrackRole track_role,
    const char *stable_code,
    bool retryable,
    void *context
);

typedef struct MMAudioCallbacks {
    MMAudioPacketCallback on_packet;
    MMAudioErrorCallback on_error;
    void *context;
} MMAudioCallbacks;

// Returns malloc-owned UTF-8 JSON. Caller must release it with mm_string_free.
// This is read-only: it does not request permission, start capture, or open an input node.
char *mm_macos_copy_readonly_capabilities_json(void);

uint32_t mm_macos_audio_contract_abi_version(void);

// Returns malloc-owned UTF-8 JSON describing Core Audio input devices.
// This is read-only and does not start audio capture.
char *mm_macos_copy_input_devices_json(void);

// Returns frozen M1 synchronization acceptance thresholds.
MMSyncAcceptanceDto mm_macos_sync_acceptance(void);

// Compile/link and runtime type-availability boundary only. No capture object is created.
bool mm_macos_validate_screencapturekit_type_boundary(void);
bool mm_macos_validate_microphone_type_boundary(void);

void mm_string_free(char *value);

#ifdef __cplusplus
}
#endif

#endif
