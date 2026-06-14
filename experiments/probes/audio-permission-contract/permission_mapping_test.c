#include "audio_permission_contract.h"

#include <assert.h>
#include <string.h>

_Static_assert(MM_AUDIO_PERMISSION_CONTRACT_ABI_VERSION == 2, "Permission contract ABI changed");

int main(void) {
    MMPermissionObservationDto granted = mm_map_macos_microphone_permission(0);
    MMPermissionObservationDto denied = mm_map_macos_microphone_permission(1);
    MMPermissionObservationDto not_determined = mm_map_macos_microphone_permission(2);
    assert(granted.state == MM_PERMISSION_GRANTED);
    assert(denied.state == MM_PERMISSION_DENIED);
    assert(!denied.can_request_from_app);
    assert(not_determined.state == MM_PERMISSION_NOT_DETERMINED);
    assert(not_determined.can_request_from_app);

    MMPermissionObservationDto restricted = mm_map_macos_microphone_permission(3);
    assert(restricted.state == MM_PERMISSION_RESTRICTED);
    assert(!restricted.can_request_from_app);
    assert(!restricted.may_require_app_restart);
    assert(strcmp(restricted.stable_reason_code, "macos_microphone_restricted") == 0);

    MMLegacyRustPermissionProjectionDto restricted_legacy =
        mm_project_to_legacy_rust_permission(restricted);
    assert(restricted_legacy.state == MM_LEGACY_RUST_PERMISSION_UNAVAILABLE);
    assert(restricted_legacy.information_loss);
    assert(!restricted_legacy.legacy_gate_allows_start);
    assert(!restricted_legacy.must_use_source_preflight);
    assert(strcmp(restricted_legacy.stable_reason_code, "macos_microphone_restricted") == 0);

    MMPermissionObservationDto screen_false = mm_map_macos_system_audio_preflight(false);
    assert(screen_false.state == MM_PERMISSION_NOT_GRANTED_OR_NOT_DETERMINED);
    assert(screen_false.can_request_from_app);
    assert(screen_false.may_require_app_restart);
    MMLegacyRustPermissionProjectionDto screen_false_legacy =
        mm_project_to_legacy_rust_permission(screen_false);
    assert(screen_false_legacy.state == MM_LEGACY_RUST_PERMISSION_UNAVAILABLE);
    assert(screen_false_legacy.information_loss);
    assert(!screen_false_legacy.legacy_gate_allows_start);

    MMPermissionObservationDto loopback = mm_windows_loopback_permission();
    assert(loopback.state == MM_PERMISSION_NOT_APPLICABLE);
    assert(!loopback.can_request_from_app);
    MMLegacyRustPermissionProjectionDto loopback_legacy =
        mm_project_to_legacy_rust_permission(loopback);
    assert(loopback_legacy.state == MM_LEGACY_RUST_PERMISSION_UNAVAILABLE);
    assert(loopback_legacy.information_loss);
    assert(!loopback_legacy.legacy_gate_allows_start);
    assert(loopback_legacy.must_use_source_preflight);

    MMPermissionObservationDto unknown_macos = mm_map_macos_microphone_permission(999);
    MMPermissionObservationDto unknown_windows = mm_map_windows_microphone_permission(999);
    MMPermissionObservationDto windows_denied = mm_map_windows_microphone_permission(1);
    MMPermissionObservationDto windows_unavailable = mm_map_windows_microphone_permission(4);
    assert(windows_denied.state == MM_PERMISSION_DENIED);
    assert(windows_unavailable.state == MM_PERMISSION_UNAVAILABLE);
    assert(unknown_macos.state == MM_PERMISSION_UNKNOWN);
    assert(unknown_windows.state == MM_PERMISSION_UNKNOWN);

    MMLegacyRustPermissionProjectionDto granted_legacy =
        mm_project_to_legacy_rust_permission(granted);
    MMLegacyRustPermissionProjectionDto denied_legacy =
        mm_project_to_legacy_rust_permission(denied);
    MMLegacyRustPermissionProjectionDto not_determined_legacy =
        mm_project_to_legacy_rust_permission(not_determined);
    MMLegacyRustPermissionProjectionDto unknown_legacy =
        mm_project_to_legacy_rust_permission(unknown_macos);
    assert(granted_legacy.state == MM_LEGACY_RUST_PERMISSION_GRANTED);
    assert(!granted_legacy.information_loss);
    assert(granted_legacy.legacy_gate_allows_start);
    assert(denied_legacy.state == MM_LEGACY_RUST_PERMISSION_DENIED);
    assert(!denied_legacy.information_loss);
    assert(!denied_legacy.legacy_gate_allows_start);
    assert(not_determined_legacy.state == MM_LEGACY_RUST_PERMISSION_NOT_DETERMINED);
    assert(!not_determined_legacy.information_loss);
    assert(!not_determined_legacy.legacy_gate_allows_start);
    assert(unknown_legacy.state == MM_LEGACY_RUST_PERMISSION_UNAVAILABLE);
    assert(unknown_legacy.information_loss);
    assert(!unknown_legacy.legacy_gate_allows_start);

    MMPermissionObservationDto future_observation = {
        .state = (MMUnifiedPermissionState)999,
        .can_request_from_app = true,
        .may_require_app_restart = true,
        .stable_reason_code = "future_permission_state",
    };
    MMLegacyRustPermissionProjectionDto future_legacy =
        mm_project_to_legacy_rust_permission(future_observation);
    assert(future_legacy.state == MM_LEGACY_RUST_PERMISSION_UNAVAILABLE);
    assert(future_legacy.information_loss);
    assert(!future_legacy.legacy_gate_allows_start);
    assert(strcmp(future_legacy.stable_reason_code, "permission_projection_unreachable") == 0);

    return 0;
}
