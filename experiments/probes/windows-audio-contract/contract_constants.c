#include "wasapi_audio_contract.h"

uint32_t mm_windows_audio_contract_abi_version(void) {
    return MM_WINDOWS_AUDIO_CONTRACT_ABI_VERSION;
}

MMWSyncAcceptanceDto mm_windows_sync_acceptance(void) {
    MMWSyncAcceptanceDto value;
    value.max_absolute_offset_ms = MM_SYNC_MAX_ABSOLUTE_OFFSET_MS;
    value.max_added_drift_ms = MM_SYNC_MAX_ADDED_DRIFT_MS;
    value.max_unexpected_silence_ms = MM_MAX_UNEXPECTED_SILENCE_MS;
    value.checkpoints_minutes[0] = 5;
    value.checkpoints_minutes[1] = 15;
    value.checkpoints_minutes[2] = 30;
    return value;
}
