#include "audio_timing_contract.h"

#include <limits.h>

enum {
    MM_MAX_ABSOLUTE_OFFSET_MS = 200,
    MM_MAX_ADDED_DRIFT_MS = 100,
    MM_MAX_UNEXPECTED_SILENCE_MS = 250,
};

static int64_t mm_abs_i64(int64_t value) {
    return value < 0 ? -value : value;
}

MMSyncEvaluationDto mm_evaluate_sync(MMSyncMeasurementDto measurement) {
    MMSyncEvaluationDto result;
    result.checkpoints_within_limit =
        mm_abs_i64(measurement.offset_at_5_minutes_ms) <= MM_MAX_ABSOLUTE_OFFSET_MS
        && mm_abs_i64(measurement.offset_at_15_minutes_ms) <= MM_MAX_ABSOLUTE_OFFSET_MS
        && mm_abs_i64(measurement.offset_at_30_minutes_ms) <= MM_MAX_ABSOLUTE_OFFSET_MS;
    result.added_drift_within_limit =
        mm_abs_i64(
            (int64_t)measurement.offset_at_30_minutes_ms
            - (int64_t)measurement.offset_at_5_minutes_ms
        )
        <= MM_MAX_ADDED_DRIFT_MS;
    result.silence_within_limit =
        measurement.max_unexpected_silence_ms <= MM_MAX_UNEXPECTED_SILENCE_MS;
    result.passed = measurement.timestamps_valid
        && result.checkpoints_within_limit
        && result.added_drift_within_limit
        && result.silence_within_limit;
    return result;
}

uint32_t mm_segment_index_for_effective_time(
    uint64_t effective_duration_ms,
    uint64_t segment_duration_ms
) {
    if (segment_duration_ms == 0) {
        return 0;
    }
    uint64_t index = effective_duration_ms / segment_duration_ms;
    return index > UINT32_MAX ? UINT32_MAX : (uint32_t)index;
}

uint64_t mm_segment_started_offset_ms(uint32_t segment_index, uint64_t segment_duration_ms) {
    return (uint64_t)segment_index * segment_duration_ms;
}
