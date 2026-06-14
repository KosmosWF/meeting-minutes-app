# macOS Audio Contract Compile Probe

This probe validates the native type, link, C ABI, capability DTO, and synchronization-threshold boundaries for the macOS audio adapter.

It is intentionally isolated from `src/` and `src-tauri/`.

## Safety Boundary

The probe does not:

- request microphone or screen/system-audio permission;
- create or start an `SCStream`;
- access or start `AVAudioEngine.inputNode`;
- capture, write, mix, or delete audio;
- install dependencies.

The optional runtime mode performs only:

- runtime class availability checks;
- `AVCaptureDevice.authorizationStatusForMediaType:` read-only microphone status;
- `CGPreflightScreenCaptureAccess()` read-only preflight;
- Core Audio input-device enumeration and metadata reads.

## Build

```sh
./experiments/probes/macos-audio-contract/build-probe.sh
```

Build and run the read-only checks:

```sh
./experiments/probes/macos-audio-contract/readonly-check.sh
```

Run the complete compile, read-only, and forbidden-symbol audit:

```sh
./experiments/probes/macos-audio-contract/verify-all.sh
```

Both scripts are executable. `build-probe.sh` never runs the resulting binary unless
`RUN_READONLY_PROBE=1` is explicitly set. `readonly-check.sh` is the named, repeatable
entry point for the allowed read-only runtime checks.

`safety-audit.sh` fails if probe source or the linked binary references permission-request
or capture-start APIs. It intentionally permits only status/preflight and device metadata
queries.

## Frozen M1 Contract Encoded Here

- User modes: `microphone_only` and `microphone_and_system`; system-only is diagnostic.
- Dual-source start requires both sources.
- Capture output: WAV, PCM 16-bit, target 48 kHz.
- Microphone target is mono; system audio preserves output channel count.
- Default segment: 10 minutes; allowed values: 5/10/15/20/30; custom acceptance uses 5 minutes.
- Synchronization checkpoints: 5/15/30 minutes.
- Maximum offset at each checkpoint: 200 ms.
- Maximum added drift from minute 5 to minute 30: 100 ms.
- Unexpected continuous silence over 250 ms fails the long dual-source run.

## Future Adapter Boundary

`macos_audio_contract.h` is a compile-checked proposal for a thin C ABI. It deliberately does not implement capture. Future native callbacks must copy audio bytes before returning and must not write files, resample, hash, access SQLite, or emit UI events from the native callback.

The packet DTO supports multiple buffer planes because macOS audio may be non-interleaved.
Pointers in `MMAudioPacketDto` and its planes are callback-lifetime borrows only. Rust must
copy every plane before the callback returns.
