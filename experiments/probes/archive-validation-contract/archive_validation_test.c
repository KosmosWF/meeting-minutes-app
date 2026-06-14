#include "archive_validation_contract.h"

#include <assert.h>
#include <string.h>

_Static_assert(MM_ARCHIVE_VALIDATION_CONTRACT_ABI_VERSION == 1, "Archive ABI changed");

static MMArchiveValidationFacts valid_facts(void) {
    MMArchiveValidationFacts facts = {
        .compression_completed = true,
        .formal_archive_exists = true,
        .full_decode_succeeded = true,
        .playback_probe_succeeded = true,
        .checksum_matches = true,
        .duration_matches = true,
        .sample_rate_matches = true,
        .channel_count_matches = true,
        .source_manifest_persisted = true,
        .all_sources_complete_or_recovered = true,
    };
    return facts;
}

static MMArchiveDeleteRequest valid_delete_request(void) {
    MMArchiveDeleteRequest request = {
        .persisted_archive_state = MM_ARCHIVE_VERIFIED,
        .explicit_user_approval = true,
        .formal_archive_reverified = true,
        .validation_only_mode = true,
        .source_file_ids = {"source-microphone", "source-system"},
        .source_file_count = 2,
    };
    return request;
}

int main(void) {
    MMArchiveValidationDecision verified = mm_validate_archive_candidate(valid_facts());
    assert(verified.state == MM_ARCHIVE_VERIFIED);
    assert(verified.delete_gate_open);
    assert(verified.originals_must_be_retained);

    MMArchiveValidationFacts decode_failure = valid_facts();
    decode_failure.full_decode_succeeded = false;
    MMArchiveValidationDecision failed = mm_validate_archive_candidate(decode_failure);
    assert(failed.state == MM_ARCHIVE_FAILED);
    assert(!failed.delete_gate_open);
    assert(failed.originals_must_be_retained);
    assert(strcmp(failed.stable_reason_code, "archive_decode_or_playback_failed") == 0);

    MMArchiveValidationFacts checksum_failure = valid_facts();
    checksum_failure.checksum_matches = false;
    failed = mm_validate_archive_candidate(checksum_failure);
    assert(failed.state == MM_ARCHIVE_FAILED);
    assert(failed.originals_must_be_retained);

    MMArchiveValidationFacts manifest_failure = valid_facts();
    manifest_failure.source_manifest_persisted = false;
    failed = mm_validate_archive_candidate(manifest_failure);
    assert(failed.state == MM_ARCHIVE_FAILED);
    assert(failed.originals_must_be_retained);

    MMArchiveDeletePlan dry_run = mm_plan_original_cleanup(valid_delete_request());
    assert(dry_run.next_state == MM_ARCHIVE_DELETE_ORIGINALS_PENDING);
    assert(dry_run.dry_run_only);
    assert(!dry_run.recursive_delete_allowed);
    assert(dry_run.real_delete_call_count == 0);
    assert(dry_run.planned_source_count == 2);

    MMArchiveDeleteRequest unverified = valid_delete_request();
    unverified.persisted_archive_state = MM_ARCHIVE_FAILED;
    MMArchiveDeletePlan blocked = mm_plan_original_cleanup(unverified);
    assert(blocked.next_state == MM_ARCHIVE_FAILED);
    assert(blocked.real_delete_call_count == 0);

    MMArchiveDeleteRequest no_approval = valid_delete_request();
    no_approval.explicit_user_approval = false;
    blocked = mm_plan_original_cleanup(no_approval);
    assert(blocked.next_state == MM_ARCHIVE_VERIFIED);
    assert(strcmp(blocked.stable_reason_code, "explicit_delete_approval_required") == 0);

    MMArchiveDeleteRequest no_reverify = valid_delete_request();
    no_reverify.formal_archive_reverified = false;
    blocked = mm_plan_original_cleanup(no_reverify);
    assert(strcmp(blocked.stable_reason_code, "formal_archive_reverification_failed") == 0);

    MMArchiveDeleteRequest duplicate_sources = valid_delete_request();
    duplicate_sources.source_file_ids[1] = "source-microphone";
    blocked = mm_plan_original_cleanup(duplicate_sources);
    assert(strcmp(blocked.stable_reason_code, "persisted_source_manifest_invalid") == 0);

    MMArchiveDeleteRequest real_delete = valid_delete_request();
    real_delete.validation_only_mode = false;
    blocked = mm_plan_original_cleanup(real_delete);
    assert(strcmp(blocked.stable_reason_code, "phase_one_real_delete_forbidden") == 0);
    assert(blocked.real_delete_call_count == 0);

    return 0;
}
