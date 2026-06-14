#ifndef AUDIO_PERMISSION_CONTRACT_H
#define AUDIO_PERMISSION_CONTRACT_H

#include <stdbool.h>
#include <stdint.h>

#define MM_AUDIO_PERMISSION_CONTRACT_ABI_VERSION 2

typedef enum MMUnifiedPermissionState {
    MM_PERMISSION_GRANTED = 0,
    MM_PERMISSION_DENIED = 1,
    MM_PERMISSION_NOT_DETERMINED = 2,
    MM_PERMISSION_RESTRICTED = 3,
    MM_PERMISSION_NOT_GRANTED_OR_NOT_DETERMINED = 4,
    MM_PERMISSION_UNAVAILABLE = 5,
    MM_PERMISSION_NOT_APPLICABLE = 6,
    MM_PERMISSION_UNKNOWN = 7
} MMUnifiedPermissionState;

typedef struct MMPermissionObservationDto {
    MMUnifiedPermissionState state;
    bool can_request_from_app;
    bool may_require_app_restart;
    const char *stable_reason_code;
} MMPermissionObservationDto;

// Mirrors the current four-value Rust PermissionState. This is a lossy
// compatibility projection, not the authoritative permission fact.
typedef enum MMLegacyRustPermissionState {
    MM_LEGACY_RUST_PERMISSION_GRANTED = 0,
    MM_LEGACY_RUST_PERMISSION_DENIED = 1,
    MM_LEGACY_RUST_PERMISSION_NOT_DETERMINED = 2,
    MM_LEGACY_RUST_PERMISSION_UNAVAILABLE = 3
} MMLegacyRustPermissionState;

typedef struct MMLegacyRustPermissionProjectionDto {
    MMLegacyRustPermissionState state;
    bool information_loss;
    bool legacy_gate_allows_start;
    bool must_use_source_preflight;
    const char *stable_reason_code;
} MMLegacyRustPermissionProjectionDto;

MMPermissionObservationDto mm_map_macos_microphone_permission(uint32_t native_value);
MMPermissionObservationDto mm_map_macos_system_audio_preflight(bool granted);
MMPermissionObservationDto mm_map_windows_microphone_permission(uint32_t native_value);
MMPermissionObservationDto mm_windows_loopback_permission(void);
MMLegacyRustPermissionProjectionDto mm_project_to_legacy_rust_permission(
    MMPermissionObservationDto observation
);

#endif
