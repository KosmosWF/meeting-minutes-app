#if !defined(_WIN32)
#error "This type probe must only be compiled with a Windows SDK."
#endif

#include <audioclient.h>
#include <mmdeviceapi.h>
#include <windows.h>

#include "wasapi_audio_contract.h"

// Type and constant references only. This probe does not initialize COM, activate
// devices, open clients, start streams, or capture audio.
int main() {
    IMMDeviceEnumerator *enumerator = nullptr;
    IMMDevice *microphone_device = nullptr;
    IMMDevice *render_device = nullptr;
    IAudioClient *microphone_client = nullptr;
    IAudioClient *loopback_client = nullptr;
    IAudioCaptureClient *microphone_capture = nullptr;
    IAudioCaptureClient *loopback_capture = nullptr;
    IMMNotificationClient *notification_client = nullptr;

    const DWORD loopback_flag = AUDCLNT_STREAMFLAGS_LOOPBACK;
    const EDataFlow microphone_flow = eCapture;
    const EDataFlow render_flow = eRender;
    const AUDCLNT_SHAREMODE share_mode = AUDCLNT_SHAREMODE_SHARED;

    (void)enumerator;
    (void)microphone_device;
    (void)render_device;
    (void)microphone_client;
    (void)loopback_client;
    (void)microphone_capture;
    (void)loopback_capture;
    (void)notification_client;
    (void)loopback_flag;
    (void)microphone_flow;
    (void)render_flow;
    (void)share_mode;
    return mm_windows_audio_contract_abi_version() == 1 ? 0 : 1;
}
