#ifndef ARCHIVE_VALIDATION_CONTRACT_H
#define ARCHIVE_VALIDATION_CONTRACT_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define MM_ARCHIVE_VALIDATION_CONTRACT_ABI_VERSION 1
#define MM_ARCHIVE_MAX_SOURCE_FILES 4

typedef enum MMArchiveState {
    MM_ARCHIVE_CANDIDATE = 0,
    MM_ARCHIVE_FAILED = 1,
    MM_ARCHIVE_VERIFIED = 2,
    MM_ARCHIVE_DELETE_ORIGINALS_PENDING = 3,
    MM_ARCHIVE_DELETE_PARTIAL = 4,
    MM_ARCHIVE_ORIGINALS_DELETED = 5
} MMArchiveState;

typedef struct MMArchiveValidationFacts {
    bool compression_completed;
    bool formal_archive_exists;
    bool full_decode_succeeded;
    bool playback_probe_succeeded;
    bool checksum_matches;
    bool duration_matches;
    bool sample_rate_matches;
    bool channel_count_matches;
    bool source_manifest_persisted;
    bool all_sources_complete_or_recovered;
} MMArchiveValidationFacts;

typedef struct MMArchiveValidationDecision {
    MMArchiveState state;
    bool originals_must_be_retained;
    bool delete_gate_open;
    const char *stable_reason_code;
} MMArchiveValidationDecision;

typedef struct MMArchiveDeleteRequest {
    MMArchiveState persisted_archive_state;
    bool explicit_user_approval;
    bool formal_archive_reverified;
    bool validation_only_mode;
    const char *source_file_ids[MM_ARCHIVE_MAX_SOURCE_FILES];
    size_t source_file_count;
} MMArchiveDeleteRequest;

typedef struct MMArchiveDeletePlan {
    MMArchiveState next_state;
    bool dry_run_only;
    bool recursive_delete_allowed;
    uint32_t real_delete_call_count;
    size_t planned_source_count;
    const char *stable_reason_code;
} MMArchiveDeletePlan;

MMArchiveValidationDecision mm_validate_archive_candidate(MMArchiveValidationFacts facts);
MMArchiveDeletePlan mm_plan_original_cleanup(MMArchiveDeleteRequest request);

#endif
