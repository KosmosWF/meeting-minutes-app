#include "audio_permission_contract.h"

enum {
    MM_MACOS_MICROPHONE_AUTHORIZED = 0,
    MM_MACOS_MICROPHONE_DENIED = 1,
    MM_MACOS_MICROPHONE_NOT_DETERMINED = 2,
    MM_MACOS_MICROPHONE_RESTRICTED = 3,
};

enum {
    MM_WINDOWS_MICROPHONE_ALLOWED = 0,
    MM_WINDOWS_MICROPHONE_DENIED = 1,
    MM_WINDOWS_MICROPHONE_NOT_DETERMINED = 2,
    MM_WINDOWS_MICROPHONE_RESTRICTED = 3,
    MM_WINDOWS_MICROPHONE_UNAVAILABLE = 4,
};

static MMPermissionObservationDto mm_observation(
    MMUnifiedPermissionState state,
    bool can_request,
    bool may_require_restart,
    const char *reason
) {
    MMPermissionObservationDto result;
    result.state = state;
    result.can_request_from_app = can_request;
    result.may_require_app_restart = may_require_restart;
    result.stable_reason_code = reason;
    return result;
}

static MMLegacyRustPermissionProjectionDto mm_legacy_projection(
    MMLegacyRustPermissionState state,
    bool information_loss,
    bool legacy_gate_allows_start,
    bool must_use_source_preflight,
    const char *reason
) {
    MMLegacyRustPermissionProjectionDto result;
    result.state = state;
    result.information_loss = information_loss;
    result.legacy_gate_allows_start = legacy_gate_allows_start;
    result.must_use_source_preflight = must_use_source_preflight;
    result.stable_reason_code = reason;
    return result;
}

MMPermissionObservationDto mm_map_macos_microphone_permission(uint32_t native_value) {
    switch (native_value) {
        case MM_MACOS_MICROPHONE_AUTHORIZED:
            return mm_observation(MM_PERMISSION_GRANTED, false, false, "macos_microphone_authorized");
        case MM_MACOS_MICROPHONE_DENIED:
            return mm_observation(MM_PERMISSION_DENIED, false, false, "macos_microphone_denied");
        case MM_MACOS_MICROPHONE_NOT_DETERMINED:
            return mm_observation(MM_PERMISSION_NOT_DETERMINED, true, false, "macos_microphone_not_determined");
        case MM_MACOS_MICROPHONE_RESTRICTED:
            return mm_observation(MM_PERMISSION_RESTRICTED, false, false, "macos_microphone_restricted");
        default:
            return mm_observation(MM_PERMISSION_UNKNOWN, false, false, "macos_microphone_unknown");
    }
}

MMPermissionObservationDto mm_map_macos_system_audio_preflight(bool granted) {
    if (granted) {
        return mm_observation(MM_PERMISSION_GRANTED, false, false, "macos_system_audio_preflight_granted");
    }
    return mm_observation(
        MM_PERMISSION_NOT_GRANTED_OR_NOT_DETERMINED,
        true,
        true,
        "macos_system_audio_preflight_not_granted_or_not_determined"
    );
}

MMPermissionObservationDto mm_map_windows_microphone_permission(uint32_t native_value) {
    switch (native_value) {
        case MM_WINDOWS_MICROPHONE_ALLOWED:
            return mm_observation(MM_PERMISSION_GRANTED, false, false, "windows_microphone_allowed");
        case MM_WINDOWS_MICROPHONE_DENIED:
            return mm_observation(MM_PERMISSION_DENIED, false, false, "windows_microphone_denied");
        case MM_WINDOWS_MICROPHONE_NOT_DETERMINED:
            return mm_observation(MM_PERMISSION_NOT_DETERMINED, true, false, "windows_microphone_not_determined");
        case MM_WINDOWS_MICROPHONE_RESTRICTED:
            return mm_observation(MM_PERMISSION_RESTRICTED, false, false, "windows_microphone_restricted");
        case MM_WINDOWS_MICROPHONE_UNAVAILABLE:
            return mm_observation(MM_PERMISSION_UNAVAILABLE, false, false, "windows_microphone_privacy_api_unavailable");
        default:
            return mm_observation(MM_PERMISSION_UNKNOWN, false, false, "windows_microphone_unknown");
    }
}

MMPermissionObservationDto mm_windows_loopback_permission(void) {
    return mm_observation(MM_PERMISSION_NOT_APPLICABLE, false, false, "windows_loopback_permission_not_applicable");
}

MMLegacyRustPermissionProjectionDto mm_project_to_legacy_rust_permission(
    MMPermissionObservationDto observation
) {
    switch (observation.state) {
        case MM_PERMISSION_GRANTED:
            return mm_legacy_projection(
                MM_LEGACY_RUST_PERMISSION_GRANTED,
                false,
                true,
                false,
                observation.stable_reason_code
            );
        case MM_PERMISSION_DENIED:
            return mm_legacy_projection(
                MM_LEGACY_RUST_PERMISSION_DENIED,
                false,
                false,
                false,
                observation.stable_reason_code
            );
        case MM_PERMISSION_NOT_DETERMINED:
            return mm_legacy_projection(
                MM_LEGACY_RUST_PERMISSION_NOT_DETERMINED,
                false,
                false,
                false,
                observation.stable_reason_code
            );
        case MM_PERMISSION_NOT_APPLICABLE:
            return mm_legacy_projection(
                MM_LEGACY_RUST_PERMISSION_UNAVAILABLE,
                true,
                false,
                true,
                observation.stable_reason_code
            );
        case MM_PERMISSION_RESTRICTED:
        case MM_PERMISSION_NOT_GRANTED_OR_NOT_DETERMINED:
        case MM_PERMISSION_UNAVAILABLE:
        case MM_PERMISSION_UNKNOWN:
            return mm_legacy_projection(
                MM_LEGACY_RUST_PERMISSION_UNAVAILABLE,
                observation.state != MM_PERMISSION_UNAVAILABLE,
                false,
                false,
                observation.stable_reason_code
            );
    }

    return mm_legacy_projection(
        MM_LEGACY_RUST_PERMISSION_UNAVAILABLE,
        true,
        false,
        false,
        "permission_projection_unreachable"
    );
}
