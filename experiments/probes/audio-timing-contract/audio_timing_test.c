#include "audio_timing_contract.h"

#include <assert.h>

int main(void) {
    MMSyncEvaluationDto passing = mm_evaluate_sync((MMSyncMeasurementDto){
        .offset_at_5_minutes_ms = 80,
        .offset_at_15_minutes_ms = 120,
        .offset_at_30_minutes_ms = 170,
        .max_unexpected_silence_ms = 250,
        .timestamps_valid = true,
    });
    assert(passing.passed);

    MMSyncEvaluationDto excessive_drift = mm_evaluate_sync((MMSyncMeasurementDto){
        .offset_at_5_minutes_ms = -20,
        .offset_at_15_minutes_ms = 50,
        .offset_at_30_minutes_ms = 100,
        .max_unexpected_silence_ms = 0,
        .timestamps_valid = true,
    });
    assert(!excessive_drift.added_drift_within_limit);
    assert(!excessive_drift.passed);

    MMSyncEvaluationDto excessive_silence = mm_evaluate_sync((MMSyncMeasurementDto){
        .offset_at_5_minutes_ms = 0,
        .offset_at_15_minutes_ms = 0,
        .offset_at_30_minutes_ms = 0,
        .max_unexpected_silence_ms = 251,
        .timestamps_valid = true,
    });
    assert(!excessive_silence.passed);

    assert(mm_segment_index_for_effective_time(0, 600000) == 0);
    assert(mm_segment_index_for_effective_time(599999, 600000) == 0);
    assert(mm_segment_index_for_effective_time(600000, 600000) == 1);
    assert(mm_segment_index_for_effective_time(1830000, 600000) == 3);
    assert(mm_segment_started_offset_ms(3, 600000) == 1800000);
    return 0;
}
