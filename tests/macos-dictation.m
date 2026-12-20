// Exercise the real recognition callback without opening a microphone.
#import <AVFoundation/AVFoundation.h>
#import <Speech/Speech.h>
#include <assert.h>

@interface TestEngine : NSObject
@end
@implementation TestEngine
- (id)inputNode { return self; }
- (id)outputFormatForBus:(NSUInteger)bus {
    return [[AVAudioFormat alloc] initStandardFormatWithSampleRate:16000 channels:1];
}
- (void)installTapOnBus:(NSUInteger)bus bufferSize:(unsigned)size format:(id)format block:(id)block {}
- (void)removeTapOnBus:(NSUInteger)bus {}
- (void)stop {}
- (BOOL)startAndReturnError:(id *)error { return YES; }
@end

#define AVAudioEngine TestEngine
#import "../src-tauri/src/dictation.m"

@interface TestSpeech : NSObject
@property(copy) void (^callback)(id, NSError *);
@property(copy) NSString *formattedString;
@property BOOL isFinal;
@property(strong) id speechRecognitionMetadata;
@end
@implementation TestSpeech
- (BOOL)isAvailable { return YES; }
- (BOOL)supportsOnDeviceRecognition { return YES; }
- (id)bestTranscription { return self; }
- (id)recognitionTaskWithRequest:(id)request resultHandler:(void (^)(id, NSError *))handler {
    self.callback = handler;
    return self;
}
- (void)cancel {}
@end

static NSMutableArray *events;
static void record(const char *state, const char *text) {
    [events addObject:[NSString stringWithFormat:@"%s:%s",state,text]];
}

int main(void) {
    @autoreleasepool {
        events = [NSMutableArray array];
        TestSpeech *speech = [TestSpeech new];
        active = [IonDictation new];
        active.recognizer = (id)speech;
        active.emit = record;
        beginListening(++generation);
        for (NSString *phrase in @[@"first", @"second", @"second"]) {
            TestSpeech *partial = [TestSpeech new];
            partial.formattedString = phrase;
            speech.callback(partial,nil);
            TestSpeech *pause = [TestSpeech new];
            pause.formattedString = phrase;
            pause.speechRecognitionMetadata = [NSObject new];
            speech.callback(pause,nil);
        }
        dispatch_async(dispatch_get_main_queue(), ^{
            assert(generation == 1 && active.request);
            ion_dictation_stop(false);
            speech.isFinal = YES;
            speech.callback(speech,nil);
            dispatch_async(dispatch_get_main_queue(), ^{
                assert(!active);
                assert([[events componentsJoinedByString:@","] isEqualToString:
                    @"listening:,partial:first,segment:first,partial:second,segment:second,partial:second,segment:second,final:"]);
                exit(0);
            });
        });
        dispatch_main();
    }
}
