#import "macos_audio_contract.h"

#import <AVFoundation/AVFoundation.h>
#import <AVFAudio/AVFAudio.h>
#import <CoreAudio/CoreAudio.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreMedia/CoreMedia.h>
#import <Foundation/Foundation.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>

static NSString *MMPermissionStateName(MMAudioPermissionState state) {
    switch (state) {
        case MM_AUDIO_PERMISSION_GRANTED:
            return @"granted";
        case MM_AUDIO_PERMISSION_DENIED:
            return @"denied";
        case MM_AUDIO_PERMISSION_NOT_DETERMINED:
            return @"not_determined";
        case MM_AUDIO_PERMISSION_RESTRICTED:
            return @"restricted";
        case MM_AUDIO_PERMISSION_UNAVAILABLE:
            return @"unavailable";
    }
}

static MMAudioPermissionState MMMicrophonePermissionState(void) {
    switch ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]) {
        case AVAuthorizationStatusAuthorized:
            return MM_AUDIO_PERMISSION_GRANTED;
        case AVAuthorizationStatusDenied:
            return MM_AUDIO_PERMISSION_DENIED;
        case AVAuthorizationStatusNotDetermined:
            return MM_AUDIO_PERMISSION_NOT_DETERMINED;
        case AVAuthorizationStatusRestricted:
            return MM_AUDIO_PERMISSION_RESTRICTED;
    }
}

static char *MMCopyJson(id object) {
    NSError *error = nil;
    NSData *data = [NSJSONSerialization dataWithJSONObject:object
                                                   options:NSJSONWritingPrettyPrinted | NSJSONWritingSortedKeys
                                                     error:&error];
    if (data == nil) {
        NSString *fallback = [NSString stringWithFormat:
            @"{\"error\":\"json_serialization_failed\",\"detail\":\"%@\"}",
            error.localizedDescription ?: @"unknown"];
        return strdup(fallback.UTF8String);
    }
    NSString *json = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    return strdup(json.UTF8String);
}

static bool MMReadProperty(
    AudioObjectID object_id,
    AudioObjectPropertySelector selector,
    AudioObjectPropertyScope scope,
    void *data,
    UInt32 *data_size
) {
    AudioObjectPropertyAddress address = {
        .mSelector = selector,
        .mScope = scope,
        .mElement = kAudioObjectPropertyElementMain,
    };
    return AudioObjectGetPropertyData(object_id, &address, 0, NULL, data_size, data) == noErr;
}

static NSString *MMDeviceString(AudioObjectID device_id, AudioObjectPropertySelector selector) {
    CFStringRef value = NULL;
    UInt32 size = sizeof(value);
    if (!MMReadProperty(
            device_id,
            selector,
            kAudioObjectPropertyScopeGlobal,
            &value,
            &size
        ) || value == NULL) {
        return @"";
    }
    return CFBridgingRelease(value);
}

static UInt32 MMDeviceInputChannelCount(AudioObjectID device_id) {
    AudioObjectPropertyAddress address = {
        .mSelector = kAudioDevicePropertyStreamConfiguration,
        .mScope = kAudioDevicePropertyScopeInput,
        .mElement = kAudioObjectPropertyElementMain,
    };
    UInt32 size = 0;
    if (AudioObjectGetPropertyDataSize(device_id, &address, 0, NULL, &size) != noErr || size == 0) {
        return 0;
    }

    AudioBufferList *buffer_list = malloc(size);
    if (buffer_list == NULL) {
        return 0;
    }
    UInt32 channel_count = 0;
    if (AudioObjectGetPropertyData(device_id, &address, 0, NULL, &size, buffer_list) == noErr) {
        for (UInt32 index = 0; index < buffer_list->mNumberBuffers; index++) {
            channel_count += buffer_list->mBuffers[index].mNumberChannels;
        }
    }
    free(buffer_list);
    return channel_count;
}

char *mm_macos_copy_readonly_capabilities_json(void) {
    @autoreleasepool {
        MMAudioPermissionState microphone_permission = MMMicrophonePermissionState();
        bool screen_capture_preflight = CGPreflightScreenCaptureAccess();

        NSDictionary *result = @{
            @"schemaVersion": @1,
            @"platform": @"macos",
            @"minimumSystemVersion": @"13.0",
            @"readonlyProbe": @YES,
            @"requestsPermission": @NO,
            @"startsCapture": @NO,
            @"routes": @{
                @"systemAudio": @"ScreenCaptureKit.SCStreamOutputTypeAudio",
                @"microphone": @"AVAudioEngine.inputNode + Core Audio device metadata",
            },
            @"runtimeTypes": @{
                @"SCStream": @((BOOL)(NSClassFromString(@"SCStream") != nil)),
                @"SCStreamConfiguration": @((BOOL)(NSClassFromString(@"SCStreamConfiguration") != nil)),
                @"AVAudioEngine": @((BOOL)(NSClassFromString(@"AVAudioEngine") != nil)),
            },
            @"permissions": @{
                @"microphone": MMPermissionStateName(microphone_permission),
                // Screen capture has no public not-determined/denied distinction in preflight.
                @"systemAudio": screen_capture_preflight ? @"granted" : @"not_granted_or_not_determined",
            },
            @"frozenDefaults": @{
                @"defaultUserSourceMode": @"microphone_only",
                @"diagnosticSystemOnlyMode": @YES,
                @"dualSourceRequiresBothSources": @YES,
                @"targetSampleRateHz": @(MM_TARGET_SAMPLE_RATE_HZ),
                @"captureCodec": @"pcm_s16le",
                @"captureContainer": @"wav",
                @"microphoneChannels": @1,
                @"systemChannels": @"preserve_output_channel_count",
                @"defaultSegmentMinutes": @(MM_DEFAULT_SEGMENT_MINUTES),
                @"allowedSegmentMinutes": @[@5, @10, @15, @20, @30],
                @"customAcceptanceSegmentMinutes": @(MM_CUSTOM_SEGMENT_MINUTES),
                @"retainOriginalAudio": @YES,
                @"automaticDeviceSwitch": @NO,
            },
        };
        return MMCopyJson(result);
    }
}

uint32_t mm_macos_audio_contract_abi_version(void) {
    return MM_MACOS_AUDIO_CONTRACT_ABI_VERSION;
}

char *mm_macos_copy_input_devices_json(void) {
    @autoreleasepool {
        AudioObjectID default_input = kAudioObjectUnknown;
        UInt32 default_size = sizeof(default_input);
        MMReadProperty(
            kAudioObjectSystemObject,
            kAudioHardwarePropertyDefaultInputDevice,
            kAudioObjectPropertyScopeGlobal,
            &default_input,
            &default_size
        );

        AudioObjectPropertyAddress address = {
            .mSelector = kAudioHardwarePropertyDevices,
            .mScope = kAudioObjectPropertyScopeGlobal,
            .mElement = kAudioObjectPropertyElementMain,
        };
        UInt32 size = 0;
        OSStatus size_status = AudioObjectGetPropertyDataSize(
            kAudioObjectSystemObject,
            &address,
            0,
            NULL,
            &size
        );
        if (size_status != noErr || size == 0) {
            return MMCopyJson(@{
                @"schemaVersion": @1,
                @"devices": @[],
                @"error": @"core_audio_device_list_unavailable",
                @"readonlyProbe": @YES,
            });
        }

        AudioObjectID *device_ids = malloc(size);
        if (device_ids == NULL) {
            return MMCopyJson(@{
                @"schemaVersion": @1,
                @"devices": @[],
                @"error": @"allocation_failed",
                @"readonlyProbe": @YES,
            });
        }
        OSStatus list_status = AudioObjectGetPropertyData(
            kAudioObjectSystemObject,
            &address,
            0,
            NULL,
            &size,
            device_ids
        );
        if (list_status != noErr) {
            free(device_ids);
            return MMCopyJson(@{
                @"schemaVersion": @1,
                @"devices": @[],
                @"error": @"core_audio_device_list_failed",
                @"readonlyProbe": @YES,
            });
        }

        NSMutableArray *devices = [NSMutableArray array];
        size_t device_count = size / sizeof(AudioObjectID);
        for (size_t index = 0; index < device_count; index++) {
            AudioObjectID device_id = device_ids[index];
            UInt32 input_channels = MMDeviceInputChannelCount(device_id);
            if (input_channels == 0) {
                continue;
            }

            Float64 sample_rate = 0;
            UInt32 sample_rate_size = sizeof(sample_rate);
            MMReadProperty(
                device_id,
                kAudioDevicePropertyNominalSampleRate,
                kAudioObjectPropertyScopeGlobal,
                &sample_rate,
                &sample_rate_size
            );

            UInt32 alive = 0;
            UInt32 alive_size = sizeof(alive);
            MMReadProperty(
                device_id,
                kAudioDevicePropertyDeviceIsAlive,
                kAudioObjectPropertyScopeGlobal,
                &alive,
                &alive_size
            );

            [devices addObject:@{
                @"stableId": MMDeviceString(device_id, kAudioDevicePropertyDeviceUID),
                @"displayName": MMDeviceString(device_id, kAudioObjectPropertyName),
                @"inputChannelCount": @(input_channels),
                @"nativeSampleRateHz": @(sample_rate),
                @"isDefault": @((BOOL)(device_id == default_input)),
                @"available": @((BOOL)(alive != 0)),
            }];
        }
        free(device_ids);
        return MMCopyJson(@{
            @"schemaVersion": @1,
            @"devices": devices,
            @"readonlyProbe": @YES,
        });
    }
}

MMSyncAcceptanceDto mm_macos_sync_acceptance(void) {
    return (MMSyncAcceptanceDto){
        .max_absolute_offset_ms = MM_SYNC_MAX_ABSOLUTE_OFFSET_MS,
        .max_added_drift_ms = MM_SYNC_MAX_ADDED_DRIFT_MS,
        .max_unexpected_silence_ms = MM_MAX_UNEXPECTED_SILENCE_MS,
        .checkpoints_minutes = {5, 15, 30},
    };
}

bool mm_macos_validate_screencapturekit_type_boundary(void) {
    SCStreamConfiguration *configuration = nil;
    id<SCStreamOutput> output = nil;
    CMSampleBufferRef sample_buffer = NULL;
    (void)configuration;
    (void)output;
    (void)sample_buffer;
    return NSClassFromString(@"SCStreamConfiguration") != nil;
}

bool mm_macos_validate_microphone_type_boundary(void) {
    AVAudioEngine *engine = nil;
    AVAudioInputNode *input_node = nil;
    AudioObjectID device_id = kAudioObjectUnknown;
    (void)engine;
    (void)input_node;
    (void)device_id;
    return NSClassFromString(@"AVAudioEngine") != nil;
}

void mm_string_free(char *value) {
    free(value);
}
