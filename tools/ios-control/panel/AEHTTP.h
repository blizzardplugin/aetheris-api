#import <Foundation/Foundation.h>

typedef void (^AEReply)(NSData *data, NSHTTPURLResponse *response, NSError *error);
void AERequest(NSString *method, NSString *path, NSDictionary<NSString *, NSString *> *query,
               NSData *body, NSString *etag, AEReply completion);
NSString *AEFailure(NSData *data, NSHTTPURLResponse *response, NSError *error);
NSString *AEConnectionFailure(NSError *error);
NSError *AEPinMismatch(void);
