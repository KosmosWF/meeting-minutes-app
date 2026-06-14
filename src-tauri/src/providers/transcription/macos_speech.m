#import <Foundation/Foundation.h>
#import <Speech/Speech.h>

static char *copy_string(NSString *value) {
  return value == nil ? NULL : strdup(value.UTF8String);
}

char *meeting_minutes_macos_transcribe_wav(const char *path,
                                           const char *locale_identifier,
                                           char **error_message) {
  @autoreleasepool {
    if (error_message != NULL) {
      *error_message = NULL;
    }

    __block SFSpeechRecognizerAuthorizationStatus status =
        [SFSpeechRecognizer authorizationStatus];
    if (status == SFSpeechRecognizerAuthorizationStatusNotDetermined) {
      dispatch_semaphore_t authorization_done = dispatch_semaphore_create(0);
      [SFSpeechRecognizer
          requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus next) {
            status = next;
            dispatch_semaphore_signal(authorization_done);
          }];
      dispatch_semaphore_wait(authorization_done, DISPATCH_TIME_FOREVER);
    }
    if (status != SFSpeechRecognizerAuthorizationStatusAuthorized) {
      if (error_message != NULL) {
        *error_message = copy_string(
            @"macOS 未授权本应用使用语音识别。请在“系统设置 > 隐私与安全性 > 语音识别”中允许后重试。");
      }
      return NULL;
    }

    NSString *locale_value =
        locale_identifier == NULL ? @"zh-CN"
                                  : [NSString stringWithUTF8String:locale_identifier];
    SFSpeechRecognizer *recognizer =
        [[SFSpeechRecognizer alloc] initWithLocale:[[NSLocale alloc]
                                                       initWithLocaleIdentifier:
                                                           locale_value]];
    if (recognizer == nil || !recognizer.available) {
      if (error_message != NULL) {
        *error_message =
            copy_string(@"macOS 当前没有可用的语音识别器。");
      }
      return NULL;
    }
    if (!recognizer.supportsOnDeviceRecognition) {
      if (error_message != NULL) {
        *error_message = copy_string(
            @"macOS 当前语言没有可用的设备端语音识别资源；为避免联网，已取消转写。");
      }
      return NULL;
    }

    NSURL *audio_url =
        [NSURL fileURLWithPath:[NSString stringWithUTF8String:path]];
    SFSpeechURLRecognitionRequest *request =
        [[SFSpeechURLRecognitionRequest alloc] initWithURL:audio_url];
    request.requiresOnDeviceRecognition = YES;
    request.shouldReportPartialResults = NO;

    dispatch_semaphore_t recognition_done = dispatch_semaphore_create(0);
    __block NSString *transcript = nil;
    __block NSString *recognition_error = nil;
    __block BOOL finished = NO;
    SFSpeechRecognitionTask *task =
        [recognizer recognitionTaskWithRequest:request
                                 resultHandler:^(SFSpeechRecognitionResult *result,
                                                 NSError *error) {
                                   if (result != nil && result.isFinal) {
                                     transcript =
                                         result.bestTranscription.formattedString;
                                   }
                                   if ((result != nil && result.isFinal) ||
                                       error != nil) {
                                     recognition_error = error.localizedDescription;
                                     if (!finished) {
                                       finished = YES;
                                       dispatch_semaphore_signal(recognition_done);
                                     }
                                   }
                                 }];
    dispatch_semaphore_wait(recognition_done, DISPATCH_TIME_FOREVER);
    [task cancel];

    if (transcript.length == 0) {
      if (error_message != NULL) {
        *error_message =
            copy_string(recognition_error ?: @"macOS Speech 未识别到文字。");
      }
      return NULL;
    }
    return copy_string(transcript);
  }
}

void meeting_minutes_free_string(char *value) { free(value); }
