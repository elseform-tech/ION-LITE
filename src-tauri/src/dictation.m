#import <AVFoundation/AVFoundation.h>
#import <Speech/Speech.h>
#include <stdbool.h>

typedef void (*IonEmit)(const char *, const char *);

// Session state and Rust callbacks are main-thread only. Each audio tap owns
// just its original request, never a reference to a later recording.
@interface IonDictation : NSObject
@property(nonatomic) IonEmit emit;
@property(nonatomic, strong) SFSpeechRecognizer *recognizer;
@property(nonatomic, strong) SFSpeechAudioBufferRecognitionRequest *request;
@property(nonatomic, strong) SFSpeechRecognitionTask *task;
@property(nonatomic, strong) AVAudioEngine *engine;
@property(nonatomic, strong) AVAudioInputNode *tap;
@property(nonatomic, copy) NSString *partial;
@end
@implementation IonDictation
@end

static IonDictation *active;
static uint64_t generation;

static void endInput(void) {
    [active.engine stop];
    [active.tap removeTapOnBus:0];
    active.tap = nil;
    active.engine = nil;
    [active.request endAudio];
    active.request = nil;
}

static void finish(const char *state, NSString *text) {
    IonEmit emit = active.emit;
    ++generation;
    endInput();
    [active.task cancel];
    active = nil;
    emit(state, text.UTF8String ?: "");
}

void ion_dictation_stop(bool cancel) {
    if (!active) return;
    if (cancel || !active.task) {
        finish("cancelled", nil);
        return;
    }
    if (!active.request) return; // Already draining the last audio buffers.
    endInput();
    uint64_t token = generation;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        if (token == generation) finish("error", @"Dictation timed out. Please try again.");
    });
}

static void beginListening(uint64_t token) {
    if (!active.recognizer.available || !active.recognizer.supportsOnDeviceRecognition) {
        finish("error", @"On-device dictation is unavailable for this language.");
        return;
    }
    // The input device can disappear between checking its format and installing the tap.
    @try {
        active.engine = [AVAudioEngine new];
        AVAudioInputNode *input = active.engine.inputNode;
        AVAudioFormat *format = [input outputFormatForBus:0];
        if (!format.channelCount || format.sampleRate <= 0) {
            finish("error", @"No microphone is available.");
            return;
        }
        SFSpeechAudioBufferRecognitionRequest *request = [SFSpeechAudioBufferRecognitionRequest new];
        request.requiresOnDeviceRecognition = YES;
        request.shouldReportPartialResults = YES;
        active.request = request;
        active.partial = nil;
        NSTimeInterval started = NSProcessInfo.processInfo.systemUptime;
        active.task = [active.recognizer recognitionTaskWithRequest:request
            resultHandler:^(SFSpeechRecognitionResult *result, NSError *error) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (token != generation) return;
                    NSString *text = result.bestTranscription.formattedString;
                    // A recognizer can finalize an utterance before the user presses Stop.
                    // Manual Stop clears request before draining, so it must never restart.
                    BOOL silence = error.code == 1110 && [error.domain isEqualToString:@"kAFAssistantErrorDomain"];
                    BOOL completed = (result.isFinal && !error) || silence;
                    if (completed && !text.length) text = active.partial;
                    // A broken recognizer must not spin through empty requests.
                    if (completed && active.request && (text.length || NSProcessInfo.processInfo.systemUptime - started > 1)) {
                        if (text.length) active.emit("segment", text.UTF8String);
                        if (token != generation || !active.request) return;
                        endInput();
                        beginListening(++generation);
                    } else if (completed && !active.request) {
                        finish("final", text);
                    } else if (error || result.isFinal) {
                        finish("error", @"Could not transcribe speech. Please try again.");
                    } else if (text.length && result.speechRecognitionMetadata) {
                        // On-device Speech can finish a phrase without finishing the task.
                        // The next partial starts over. Commit this phrase and keep the tap live.
                        active.partial = nil;
                        active.emit("segment", text.UTF8String);
                    } else if (text.length) {
                        active.partial = text;
                        active.emit("partial", text.UTF8String);
                    }
                });
            }];
        if (!active.task) {
            finish("error", @"Could not start on-device dictation.");
            return;
        }
        [input installTapOnBus:0 bufferSize:1024 format:format
            block:^(AVAudioPCMBuffer *buffer, AVAudioTime *time) {
                (void)time;
                [request appendAudioPCMBuffer:buffer];
            }];
        active.tap = input;
        if (![active.engine startAndReturnError:nil]) {
            finish("error", @"Could not start the microphone.");
            return;
        }
    } @catch (NSException *exception) {
        finish("error", @"The microphone is unavailable.");
        return;
    }
    active.emit("listening", "");
}

void ion_dictation_start(IonEmit emit) {
    if (!emit || active) return;
    active = [IonDictation new];
    active.emit = emit;
    uint64_t token = ++generation;
    for (NSString *key in @[@"NSSpeechRecognitionUsageDescription", @"NSMicrophoneUsageDescription"]) {
        id value = [NSBundle.mainBundle objectForInfoDictionaryKey:key];
        if (![value isKindOfClass:NSString.class] ||
            ![value stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet].length) {
            finish("error", @"This build does not support dictation.");
            return;
        }
    }
    emit("requesting", "");
    if (token != generation) return;
    [SFSpeechRecognizer requestAuthorization:^(SFSpeechRecognizerAuthorizationStatus status) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (token != generation) return;
            if (status != SFSpeechRecognizerAuthorizationStatusAuthorized) {
                finish("error", @"Allow Speech Recognition in System Settings to dictate.");
                return;
            }
            active.recognizer = [SFSpeechRecognizer new];
            if (!active.recognizer.supportsOnDeviceRecognition) {
                finish("error", @"On-device dictation is unavailable for this language.");
                return;
            }
            [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
                dispatch_async(dispatch_get_main_queue(), ^{
                    if (token != generation) return;
                    if (!granted) finish("error", @"Allow Microphone access in System Settings to dictate.");
                    else beginListening(token);
                });
            }];
        });
    }];
}
