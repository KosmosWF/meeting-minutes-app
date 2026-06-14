#include "archive_validation_contract.h"

#include <string.h>

MMArchiveValidationDecision mm_validate_archive_candidate(MMArchiveValidationFacts facts) {
    MMArchiveValidationDecision decision;
    memset(&decision, 0, sizeof(decision));
    decision.state = MM_ARCHIVE_FAILED;
    decision.originals_must_be_retained = true;
    decision.stable_reason_code = "archive_verification_failed";

    if (!facts.compression_completed || !facts.formal_archive_exists) {
        decision.stable_reason_code = "archive_output_incomplete";
        return decision;
    }
    if (!facts.full_decode_succeeded || !facts.playback_probe_succeeded) {
        decision.stable_reason_code = "archive_decode_or_playback_failed";
        return decision;
    }
    if (!facts.checksum_matches
        || !facts.duration_matches
        || !facts.sample_rate_matches
        || !facts.channel_count_matches) {
        decision.stable_reason_code = "archive_metadata_or_checksum_mismatch";
        return decision;
    }
    if (!facts.source_manifest_persisted || !facts.all_sources_complete_or_recovered) {
        decision.stable_reason_code = "archive_source_manifest_incomplete";
        return decision;
    }

    decision.state = MM_ARCHIVE_VERIFIED;
    decision.delete_gate_open = true;
    decision.stable_reason_code = "archive_candidate_verified";
    return decision;
}

static bool mm_valid_source_manifest(MMArchiveDeleteRequest request) {
    if (request.source_file_count == 0 || request.source_file_count > MM_ARCHIVE_MAX_SOURCE_FILES) {
        return false;
    }
    for (size_t index = 0; index < request.source_file_count; index++) {
        if (request.source_file_ids[index] == NULL || request.source_file_ids[index][0] == '\0') {
            return false;
        }
        for (size_t other = index + 1; other < request.source_file_count; other++) {
            if (request.source_file_ids[other] != NULL
                && strcmp(request.source_file_ids[index], request.source_file_ids[other]) == 0) {
                return false;
            }
        }
    }
    return true;
}

MMArchiveDeletePlan mm_plan_original_cleanup(MMArchiveDeleteRequest request) {
    MMArchiveDeletePlan plan;
    memset(&plan, 0, sizeof(plan));
    plan.next_state = request.persisted_archive_state;
    plan.dry_run_only = true;
    plan.recursive_delete_allowed = false;
    plan.real_delete_call_count = 0;
    plan.stable_reason_code = "delete_gate_closed";

    if (request.persisted_archive_state != MM_ARCHIVE_VERIFIED) {
        plan.stable_reason_code = "archive_not_persisted_verified";
        return plan;
    }
    if (!request.formal_archive_reverified) {
        plan.stable_reason_code = "formal_archive_reverification_failed";
        return plan;
    }
    if (!request.explicit_user_approval) {
        plan.stable_reason_code = "explicit_delete_approval_required";
        return plan;
    }
    if (!mm_valid_source_manifest(request)) {
        plan.stable_reason_code = "persisted_source_manifest_invalid";
        return plan;
    }
    if (!request.validation_only_mode) {
        plan.stable_reason_code = "phase_one_real_delete_forbidden";
        return plan;
    }

    plan.next_state = MM_ARCHIVE_DELETE_ORIGINALS_PENDING;
    plan.planned_source_count = request.source_file_count;
    plan.stable_reason_code = "delete_dry_run_plan_ready";
    return plan;
}
