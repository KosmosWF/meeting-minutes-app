#ifndef AUDIO_TIMING_CONTRACT_H
#define AUDIO_TIMING_CONTRACT_H

#include <stdbool.h>
#include <stdint.h>

typedef struct MMSyncMeasurementDto {
    int32_t offset_at_5_minutes_ms;
    int32_t offset_at_15_minutes_ms;
    int32_t offset_at_30_minutes_ms;
    uint32_t max_unexpected_silence_ms;
    bool timestamps_valid;
} MMSyncMeasurementDto;

typedef struct MMSyncEvaluationDto {
    bool checkpoints_within_limit;
    bool added_drift_within_limit;
    bool silence_within_limit;
    bool passed;
} MMSyncEvaluationDto;

MMSyncEvaluationDto mm_evaluate_sync(MMSyncMeasurementDto measurement);
uint32_t mm_segment_index_for_effective_time(uint64_t effective_duration_ms, uint64_t segment_duration_ms);
uint64_t mm_segment_started_offset_ms(uint32_t segment_index, uint64_t segment_duration_ms);

#endif
