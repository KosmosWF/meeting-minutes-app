#include "macos_audio_contract.h"

#include <stddef.h>

_Static_assert(MM_TARGET_SAMPLE_RATE_HZ == 48000, "M1 target sample rate changed");
_Static_assert(MM_MACOS_AUDIO_CONTRACT_ABI_VERSION == 1, "C ABI version changed");
_Static_assert(MM_SYNC_MAX_ABSOLUTE_OFFSET_MS == 200, "M1 sync offset threshold changed");
_Static_assert(MM_SYNC_MAX_ADDED_DRIFT_MS == 100, "M1 sync drift threshold changed");
_Static_assert(MM_MAX_UNEXPECTED_SILENCE_MS == 250, "M1 silence threshold changed");
_Static_assert(offsetof(MMAudioPacketDto, buffers) < offsetof(MMAudioPacketDto, buffer_count),
               "buffer pointer must precede count");

bool mm_contract_consumer_validate(void) {
    MMAudioBufferPlaneDto plane = {
        .data = NULL,
        .data_length = 0,
        .channel_count = 1,
    };
    MMAudioPacketDto packet = {
        .track_role = MM_AUDIO_TRACK_MICROPHONE,
        .presentation_time_value = 0,
        .presentation_time_scale = MM_TARGET_SAMPLE_RATE_HZ,
        .host_time = 0,
        .frame_count = 0,
        .sequence_number = 0,
        .flags = MM_AUDIO_PACKET_FLAG_NONE,
        .format = {
            .sample_rate_hz = MM_TARGET_SAMPLE_RATE_HZ,
            .channel_count = 1,
            .bits_per_channel = 32,
            .bytes_per_frame = 4,
            .format_flags = 0,
            .sample_format = MM_AUDIO_SAMPLE_FORMAT_FLOAT32,
            .interleaved = false,
        },
        .buffers = &plane,
        .buffer_count = 1,
    };
    return mm_macos_audio_contract_abi_version() == MM_MACOS_AUDIO_CONTRACT_ABI_VERSION
        && packet.buffers[0].channel_count == packet.format.channel_count;
}
