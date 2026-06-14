#include "wasapi_audio_contract.h"

#include <stddef.h>

_Static_assert(MM_WINDOWS_AUDIO_CONTRACT_ABI_VERSION == 1, "Windows audio ABI changed");
_Static_assert(MM_WINDOWS_MIN_BUILD == 22000, "Windows 11 baseline changed");
_Static_assert(MM_SYNC_MAX_ABSOLUTE_OFFSET_MS == 200, "M1 sync offset changed");
_Static_assert(MM_SYNC_MAX_ADDED_DRIFT_MS == 100, "M1 sync drift changed");
_Static_assert(MM_MAX_UNEXPECTED_SILENCE_MS == 250, "M1 silence threshold changed");
_Static_assert(offsetof(MMWAudioPacketDto, buffers) < offsetof(MMWAudioPacketDto, buffer_count),
               "buffer pointer must precede count");

int main(void) {
    MMWAudioBufferPlaneDto plane = {
        .data = NULL,
        .data_length = 0,
        .channel_count = 2,
    };
    MMWAudioPacketDto packet = {
        .source_role = MMW_AUDIO_SOURCE_SYSTEM_LOOPBACK,
        .device_position_frames = 0,
        .qpc_position_100ns = 0,
        .monotonic_sequence_number = 0,
        .frame_count = 0,
        .flags = MMW_AUDIO_PACKET_FLAG_SILENT,
        .format = {
            .sample_rate_hz = MM_TARGET_SAMPLE_RATE_HZ,
            .channel_count = 2,
            .bits_per_channel = 32,
            .bytes_per_frame = 8,
            .channel_mask = 0,
            .sample_format = MMW_AUDIO_SAMPLE_FORMAT_FLOAT32,
            .interleaved = true,
        },
        .buffers = &plane,
        .buffer_count = 1,
    };
    MMWSyncAcceptanceDto sync = mm_windows_sync_acceptance();
    MMWSourceLifecycleResultDto source = {
        .source_role = MMW_AUDIO_SOURCE_SYSTEM_LOOPBACK,
        .state = MMW_SOURCE_STARTED,
        .stable_reason_code = "started",
        .retryable = false,
        .last_device_position_frames = 0,
        .last_qpc_position_100ns = 0,
    };
    MMWLifecycleReportDto report = {
        .sources = &source,
        .source_count = 1,
        .all_requested_sources_succeeded = true,
    };
    MMWBackendEventDto queue_overflow = {
        .kind = MMW_BACKEND_EVENT_QUEUE_OVERFLOW,
        .source_role = MMW_AUDIO_SOURCE_SYSTEM_LOOPBACK,
        .qpc_position_100ns = 0,
        .stable_reason_code = "frame_sink_queue_overflow",
        .device_stable_id_utf8 = NULL,
        .retryable = true,
        .source_can_continue = true,
    };
    MMWStartPreflightDto preflight = {
        .microphone_api_available = true,
        .loopback_api_available = true,
        .microphone_permission = {
            .state = MMW_PERMISSION_GRANTED,
            .can_request_from_app = false,
            .may_require_app_restart = false,
            .stable_reason_code = "windows_microphone_allowed",
        },
        .loopback_permission = {
            .state = MMW_PERMISSION_NOT_APPLICABLE,
            .can_request_from_app = false,
            .may_require_app_restart = false,
            .stable_reason_code = "windows_loopback_permission_not_applicable",
        },
        .microphone_device_available = true,
        .render_device_available = true,
    };
    return mm_windows_audio_contract_abi_version() == 1
            && packet.buffers[0].channel_count == packet.format.channel_count
            && sync.checkpoints_minutes[2] == 30
            && report.sources[0].state == MMW_SOURCE_STARTED
            && queue_overflow.kind == MMW_BACKEND_EVENT_QUEUE_OVERFLOW
            && preflight.loopback_permission.state == MMW_PERMISSION_NOT_APPLICABLE
        ? 0
        : 1;
}
