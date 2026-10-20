#pragma once
#ifdef __cplusplus
extern "C" {
#endif
// Optional, versioned integration supplied by a verified game-side adapter.
// No such adapter has been resolved for Striker Saga 1.2.55. Registering a
// callback does not create or synthesize an iOS touch. The action runs on the
// main queue. Registration/unregistration is synchronous with that queue; keep
// context alive until unregistration returns and do not block the main queue
// while a background thread is registering.
typedef void (*SSAssistTimingAction)(void *context);
__attribute__((visibility("default")))
void SSAssistRegisterTimingAction(SSAssistTimingAction action, void *context);
#ifdef __cplusplus
}
#endif
