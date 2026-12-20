# Linux dictation benchmark

## Stop latency after reducing the capture block

The original native helper checked for Stop between blocking 100 ms PortAudio reads and decoding passes. In five instrumented trials it spent 79–100 ms finishing the read after receiving Stop. Final decoding added 15–28 ms and closing capture took about 1 ms. Releasing the recognizer and model took another 21–31 ms. The helper now reads 20 ms of audio per block, checks Stop after each block and queries partial text every five blocks. It still closes capture and releases the model before reporting final text.

| Median over six pairs | Previous packaged Rust | Revised Rust |
| --- | ---: | ---: |
| Stop to final text | 148.5 ms | 63.5 ms |
| Stop to final range | 52–204 ms | 55–83 ms |
| Stop to process exit | 152.5 ms | 67.5 ms |
| Launch to listening | 392 ms | 304.5 ms |
| Playback start to first partial | 2,004 ms | 2,309.5 ms |
| Peak helper RSS | 178.9 MiB | 182.1 MiB |

These are paired Debian 13 ARM64 trials with fresh processes and private virtual audio servers. Each pair reversed the order of the preceding pair. Both helpers used the same Vosk library, bundled model and generated audio. Each returned the final word “team” after Stop. The last two pairs overlapped exploratory audio trials. Stop took 57% less time in the median. Starting playback includes the time PulseAudio takes to deliver sound. First partial text took 306 ms longer by that measure. These timings exclude the desktop webview, human speech, physical microphones and macOS Apple Speech.

An additional 70.6-second session under simultaneous release builds retained the last word after 21 segments. It took 212 ms to finalize. A separate stress comparison during compilation stopped early when the previous binary returned only “and the message” and failed the new last-word check. The stressed trials are excluded from the table. The smaller block limits the requested audio per read, without guaranteeing a wall-clock deadline or perfect recognition.

Two supplementary comparisons used a second monitor to timestamp the first non-silent samples. Both stopped early when the previous binary failed the last-word check under heavy system load. The second attempt overlapped package verification. The revised helper finalized in 144–401 ms across the four completed supplementary trials. This leaves the effect on speech-to-first-partial latency unresolved. The primary table measures from playback launch.

The revised unsigned ARM64 Full Debian package measured 242.17 MiB compressed and 563.90 MiB installed. Its extracted helper matched the tested binary byte for byte. The package smoke test initialized Codex ACP and opened a persisted project twice under Xvfb. The clean-install evidence below belongs to the earlier package.

## Historical comparison before the block change

The native Rust helper starts the bundled US English model without a Python installation or a network connection. Compared with the previous Python helper it used about 31 MiB less peak memory in the median trial. The native helper took an extra 125 ms to report final text after Stop.

| Helper measurement | Previous Python | Native Rust |
| --- | ---: | ---: |
| Launch to listening | 690.5 ms | 514.5 ms |
| Playback start to first partial text | 2,176 ms | 1,910 ms |
| Stop to final result | 55.5 ms | 180.5 ms |
| Peak resident memory | 208.1 MiB | 177.5 MiB |
| Range of peak resident memory | 205.8–215.4 MiB | 174.4–181.2 MiB |

Each value except the ranges is the median of ten fresh helper processes. In two batches of five alternating pairs, Python ran first in each pair. The first pair in batch one took 2,773 ms and 515 ms respectively to start listening. The first pair in batch two took 1,359 ms and 1,249 ms. OS caches were shared. Package installation overlapped early trials in batch one. The second batch alone gave median startup times of 570 ms and 471 ms, respectively. Timing varies with machine load and buffering.

The benchmark used Debian 13 ARM64 containers on Docker Desktop, Vosk 0.3.45, the small US English 0.15 model, the same generated phrases and a private PulseAudio monitor. The previous helper used Python 3.13, sounddevice 0.5.3 and an isolated virtual environment. Both helpers ran as an unprivileged user. The [measurement tool](../tools/benchmark-dictation.mjs) samples the helper's Linux VmHWM and times events from stdout. Playback timing includes paplay, input buffering and speech duration until the first recognized word. Memory excludes WebKit, the Rust host and PulseAudio. The helper exits after Stop and cancellation.

## Full Debian package

| Measurement | Before | Bundled | Increase |
| --- | ---: | ---: | ---: |
| Compressed package | 199.90 MiB | 242.16 MiB | 42.26 MiB |
| Debian Installed-Size | 488.72 MiB | 563.90 MiB | 75.18 MiB |

Both unsigned packages were built with Rust 1.98.0 on the same ARM64 builder from the pre-change and updated workspaces. The old package required a separate model and speech environment. They were excluded from its package size. The installed model accounts for about 67.6 MiB, the ARM64 Vosk library 7.1 MiB and the helper 0.38 MiB. System package dependencies are separate.

The ARM64 Slim package measured 93.00 MiB compressed. Its dictation directory matched Full byte for byte. Slim requires a separately installed Codex CLI. The fresh desktop install used Full.

## Fresh install and coverage

- A separate Debian 13.8 ARM64 container started without ION-Lite, Python, Vosk or a user model. Network routing was disconnected before installation. APT used locally cached system packages and the Full .deb. Package verification passed. A first install attempt using the extra APT flag `--no-download` rejected a local file path. Retrying with normal local package installation and no network succeeded.
- The packaged desktop opened under Xvfb as an unprivileged user. In a new chat, the composer received generated speech twice, 65 seconds apart, through a virtual default microphone. Both phrases appeared in one editable draft. Stop released the microphone. A second session cancelled with Escape restored the original draft exactly.
- A separate long trial against the installed helper recorded 21 segments in 69.7 seconds, peaked at 184.6 MiB RSS, and finalized in 185 ms. The packaged desktop smoke also reopened a persisted project and initialized Codex ACP without a model prompt.
- The second phrase began with “send a message” and was transcribed as “and a message”. The benchmark checks keywords and continuity. Physical hardware and accuracy on human voices remain untested.
- Missing input produced a microphone hint. A broken user model produced a model hint and did not open an audio stream. Missing and corrupt build caches failed closed. The separate x86-64 helper passed a synthetic speech trial under emulation. Full package installation and timings cover ARM64 only.

See [Linux speech packaging and benchmarks](desktop-development.md#linux-speech-packaging-and-benchmarks) to repeat the native trial.
