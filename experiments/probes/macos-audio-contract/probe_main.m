#import "macos_audio_contract.h"

#import <Foundation/Foundation.h>

extern bool mm_contract_consumer_validate(void);

int main(void) {
    @autoreleasepool {
        char *capabilities = mm_macos_copy_readonly_capabilities_json();
        char *devices = mm_macos_copy_input_devices_json();
        MMSyncAcceptanceDto sync = mm_macos_sync_acceptance();

        printf("=== readonly capabilities ===\n%s\n", capabilities);
        printf("=== readonly input devices ===\n%s\n", devices);
        printf(
            "=== frozen sync acceptance ===\n"
            "{\"checkpointsMinutes\":[%u,%u,%u],"
            "\"maxAbsoluteOffsetMs\":%u,"
            "\"maxAddedDriftMs\":%u,"
            "\"maxUnexpectedSilenceMs\":%u}\n",
            sync.checkpoints_minutes[0],
            sync.checkpoints_minutes[1],
            sync.checkpoints_minutes[2],
            sync.max_absolute_offset_ms,
            sync.max_added_drift_ms,
            sync.max_unexpected_silence_ms
        );
        printf(
            "=== type boundaries ===\n"
            "{\"abiVersion\":%u,\"screenCaptureKit\":%s,\"microphone\":%s,\"pureCConsumer\":%s}\n",
            mm_macos_audio_contract_abi_version(),
            mm_macos_validate_screencapturekit_type_boundary() ? "true" : "false",
            mm_macos_validate_microphone_type_boundary() ? "true" : "false",
            mm_contract_consumer_validate() ? "true" : "false"
        );

        mm_string_free(capabilities);
        mm_string_free(devices);
    }
    return 0;
}
