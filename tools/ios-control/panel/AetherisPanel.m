#import <UIKit/UIKit.h>
#import <Security/Security.h>
#import <CommonCrypto/CommonDigest.h>
#import "AEManagers.h"
#import "AEHTTP.h"

// No Minecraft symbols, offsets, hooks or game memory modification.
static NSString *const AEService = @"br.aetheris.test-control";
static NSString *const AEEndpoint = @"AetherisControlEndpoint";
static NSString *const AEPin = @"AetherisControlCertificateSHA256";

@interface AetherisPanel : NSObject <NSURLSessionDelegate, NSURLSessionTaskDelegate>
@property(nonatomic, strong) UIButton *toggle;
@property(nonatomic, strong) UIView *panel;
@property(nonatomic, strong) UILabel *status;
@property(nonatomic, strong) NSArray<UIButton *> *actions;
@property(nonatomic, strong) NSURLSession *session;
@property(nonatomic, copy) NSString *activePin;
@property(nonatomic, strong) NSError *connectionFailure;
@property(nonatomic) BOOL busy;
@end

@implementation AetherisPanel

- (NSMutableDictionary *)tokenQuery {
    return [@{(__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
              (__bridge id)kSecAttrService: AEService,
              (__bridge id)kSecAttrAccount: @"agent-token"} mutableCopy];
}

- (NSString *)token {
    NSMutableDictionary *query = [self tokenQuery];
    query[(__bridge id)kSecReturnData] = @YES;
    query[(__bridge id)kSecMatchLimit] = (__bridge id)kSecMatchLimitOne;
    CFTypeRef result = NULL;
    if (SecItemCopyMatching((__bridge CFDictionaryRef)query, &result) != errSecSuccess) {
        return @"";
    }
    NSData *data = CFBridgingRelease(result);
    return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] ?: @"";
}

- (BOOL)saveToken:(NSString *)token {
    NSMutableDictionary *query = [self tokenQuery];
    NSData *data = [token dataUsingEncoding:NSUTF8StringEncoding];
    OSStatus result = SecItemUpdate((__bridge CFDictionaryRef)query,
                                   (__bridge CFDictionaryRef)@{(__bridge id)kSecValueData: data});
    if (result == errSecItemNotFound) {
        query[(__bridge id)kSecValueData] = data;
        query[(__bridge id)kSecAttrAccessible] = (__bridge id)kSecAttrAccessibleWhenUnlockedThisDeviceOnly;
        result = SecItemAdd((__bridge CFDictionaryRef)query, NULL);
    }
    return result == errSecSuccess;
}

- (UIWindow *)gameWindow {
    for (UIWindow *window in UIApplication.sharedApplication.windows) {
        if (window.isKeyWindow && !window.hidden && window.windowLevel == UIWindowLevelNormal) {
            return window;
        }
    }
    return nil;
}

- (void)install {
    if (self.toggle) { return; }
    self.toggle = [UIButton buttonWithType:UIButtonTypeSystem];
    self.toggle.backgroundColor = [UIColor colorWithRed:0.06 green:0.32 blue:0.38 alpha:0.95];
    self.toggle.tintColor = UIColor.whiteColor;
    self.toggle.layer.cornerRadius = 22;
    self.toggle.accessibilityLabel = @"Abrir controle Aetheris";
    [self.toggle setTitle:@"AE" forState:UIControlStateNormal];
    [self.toggle addTarget:self action:@selector(togglePanel) forControlEvents:UIControlEventTouchUpInside];
    [self.toggle addGestureRecognizer:[[UIPanGestureRecognizer alloc] initWithTarget:self action:@selector(drag:)]];
    self.panel = [[UIScrollView alloc] initWithFrame:CGRectMake(0, 0, 238, 366)];
    ((UIScrollView *)self.panel).contentSize = CGSizeMake(238, 366);
    self.panel.backgroundColor = [UIColor colorWithWhite:0.08 alpha:0.97];
    self.panel.layer.cornerRadius = 12;
    self.panel.hidden = YES;
    self.status = [[UILabel alloc] initWithFrame:CGRectMake(12, 8, 214, 68)];
    self.status.textColor = UIColor.whiteColor;
    self.status.font = [UIFont systemFontOfSize:13];
    self.status.numberOfLines = 4;
    self.status.text = @"Aetheris — controle remoto\nConfigure a conexão para começar.";
    [self.panel addSubview:self.status];
    NSArray *titles = @[@"Iniciar", @"Parar", @"Reiniciar", @"Consultar estado", @"Configurar conexão", @"Pastas e arquivos", @"Chat e console"];
    NSMutableArray *buttons = [NSMutableArray array];
    for (NSUInteger index = 0; index < titles.count; index++) {
        UIButton *button = [UIButton buttonWithType:UIButtonTypeSystem];
        button.frame = CGRectMake(12, 78 + index * 40, 214, 36);
        button.tag = (NSInteger)index;
        button.tintColor = UIColor.whiteColor;
        button.backgroundColor = [UIColor colorWithWhite:0.23 alpha:1];
        button.layer.cornerRadius = 6;
        [button setTitle:titles[index] forState:UIControlStateNormal];
        [button addTarget:self action:@selector(pressed:) forControlEvents:UIControlEventTouchUpInside];
        [self.panel addSubview:button];
        [buttons addObject:button];
    }
    self.actions = buttons;
    [self attach];
    [NSTimer scheduledTimerWithTimeInterval:1 target:self selector:@selector(attach)
                                 userInfo:nil repeats:YES];
}

- (void)attach {
    UIWindow *window = [self gameWindow];
    if (!window) { return; }
    if (self.toggle.superview != window) {
        [self.toggle removeFromSuperview];
        [self.panel removeFromSuperview];
        self.toggle.frame = CGRectMake(MAX(4, window.bounds.size.width - 60), 50, 44, 44);
        [window addSubview:self.panel];
        [window addSubview:self.toggle];
    }
    CGRect safe = UIEdgeInsetsInsetRect(window.bounds, window.safeAreaInsets);
    CGRect frame = self.toggle.frame;
    frame.origin.x = MAX(CGRectGetMinX(safe), MIN(frame.origin.x, CGRectGetMaxX(safe) - 44));
    frame.origin.y = MAX(CGRectGetMinY(safe), MIN(frame.origin.y, CGRectGetMaxY(safe) - 44));
    self.toggle.frame = frame;
    CGFloat x = MAX(CGRectGetMinX(safe), MIN(CGRectGetMaxX(frame) - 238, CGRectGetMaxX(safe) - 238));
    CGFloat height = MIN(366, safe.size.height);
    CGFloat y = MAX(CGRectGetMinY(safe), MIN(CGRectGetMaxY(frame) + 6, CGRectGetMaxY(safe) - height));
    self.panel.frame = CGRectMake(x, y, 238, height);
    [window bringSubviewToFront:self.panel];
    [window bringSubviewToFront:self.toggle];
}

- (void)drag:(UIPanGestureRecognizer *)gesture {
    UIView *parent = self.toggle.superview;
    CGPoint delta = [gesture translationInView:parent];
    self.toggle.center = CGPointMake(self.toggle.center.x + delta.x, self.toggle.center.y + delta.y);
    [gesture setTranslation:CGPointZero inView:parent];
    [self attach];
}

- (void)togglePanel {
    self.panel.hidden = !self.panel.hidden;
    if (!self.panel.hidden && !self.busy && [self token].length) { [self request:@"status"]; }
}

- (void)pressed:(UIButton *)button {
    if (self.busy) { return; }
    if (button.tag == 4) { [self configure]; return; }
    if (button.tag == 5 || button.tag == 6) {
        UIViewController *presenter = [self gameWindow].rootViewController;
        while (presenter.presentedViewController && !presenter.presentedViewController.isBeingDismissed) {
            presenter = presenter.presentedViewController;
        }
        self.panel.hidden = YES;
        if (button.tag == 5) { AEPresentFiles(presenter); } else { AEPresentChat(presenter); }
        return;
    }
    [self request:@[@"start", @"stop", @"restart", @"status"][(NSUInteger)button.tag]];
}

- (BOOL)validEndpoint:(NSString *)endpoint pin:(NSString *)pin token:(NSString *)token {
    if (!endpoint.length || !pin.length || !token.length) { return NO; }
    NSURLComponents *url = [NSURLComponents componentsWithString:endpoint];
    if (![url.scheme.lowercaseString isEqualToString:@"https"] || !url.host.length || url.user ||
        !url.URL || url.password || url.query || url.fragment ||
        (url.port && (url.port.integerValue < 1 || url.port.integerValue > 65535)) ||
        (url.path.length && ![url.path isEqualToString:@"/"])) {
        return NO;
    }
    if (pin.length != 64 || [pin rangeOfCharacterFromSet:
        [[NSCharacterSet characterSetWithCharactersInString:@"0123456789abcdef"] invertedSet]].location != NSNotFound) {
        return NO;
    }
    if (token.length < 32 || token.length > 256) { return NO; }
    for (NSUInteger index = 0; index < token.length; index++) {
        unichar character = [token characterAtIndex:index];
        if (character < 33 || character > 126) { return NO; }
    }
    return YES;
}

- (void)configure {
    UIViewController *presenter = [self gameWindow].rootViewController;
    while (presenter.presentedViewController && !presenter.presentedViewController.isBeingDismissed) {
        presenter = presenter.presentedViewController;
    }
    if (!presenter) { self.status.text = @"Não foi possível abrir a configuração agora."; return; }
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"Conexão Aetheris"
        message:@"Endereço HTTPS do agente, token e SHA-256 do certificado. Nunca use o IP 127.0.0.1 do iPhone para acessar o PC."
        preferredStyle:UIAlertControllerStyleAlert];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.placeholder = @"https://192.168.1.20:9443";
        field.text = [defaults stringForKey:AEEndpoint];
        field.keyboardType = UIKeyboardTypeURL;
        field.autocapitalizationType = UITextAutocapitalizationTypeNone;
        field.autocorrectionType = UITextAutocorrectionTypeNo;
    }];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.placeholder = @"Token do agente (32–256 caracteres)";
        field.text = [self token];
        field.secureTextEntry = YES;
        field.autocapitalizationType = UITextAutocapitalizationTypeNone;
        field.autocorrectionType = UITextAutocorrectionTypeNo;
    }];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.placeholder = @"SHA-256 (64 dígitos hexadecimais)";
        field.text = [defaults stringForKey:AEPin];
        field.autocapitalizationType = UITextAutocapitalizationTypeNone;
        field.autocorrectionType = UITextAutocorrectionTypeNo;
    }];
    [alert addAction:[UIAlertAction actionWithTitle:@"Cancelar" style:UIAlertActionStyleCancel handler:nil]];
    __weak UIAlertController *weakAlert = alert;
    [alert addAction:[UIAlertAction actionWithTitle:@"Salvar" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        UIAlertController *dialog = weakAlert;
        NSString *endpoint = [dialog.textFields[0].text stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        NSString *token = dialog.textFields[1].text;
        NSString *pin = [[dialog.textFields[2].text stringByReplacingOccurrencesOfString:@":" withString:@""] lowercaseString];
        if (![self validEndpoint:endpoint pin:pin token:token]) {
            self.status.text = @"Configuração inválida: use HTTPS, token e SHA-256 de 64 dígitos.";
            return;
        }
        if (![self saveToken:token]) {
            self.status.text = @"Não foi possível salvar no Keychain. Confira a assinatura/entitlements da IPA.";
            return;
        }
        [defaults setObject:endpoint forKey:AEEndpoint];
        [defaults setObject:pin forKey:AEPin];
        [self request:@"status"];
    }]];
    [presenter presentViewController:alert animated:YES completion:nil];
}

- (void)request:(NSString *)action {
    if (self.busy) { return; }
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    NSString *endpoint = [defaults stringForKey:AEEndpoint];
    NSString *pin = [defaults stringForKey:AEPin];
    NSString *token = [self token];
    if (![self validEndpoint:endpoint pin:pin token:token]) {
        self.status.text = @"Configure primeiro a conexão HTTPS, o token e o certificado.";
        return;
    }
    NSURLComponents *url = [NSURLComponents componentsWithString:endpoint];
    url.path = [@"/v1/" stringByAppendingString:action];
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url.URL];
    request.HTTPMethod = [action isEqualToString:@"status"] ? @"GET" : @"POST";
    [request setValue:[@"Bearer " stringByAppendingString:token] forHTTPHeaderField:@"Authorization"];
    if ([request.HTTPMethod isEqualToString:@"POST"]) {
        [request setValue:@"0" forHTTPHeaderField:@"Content-Length"];
    }
    NSURLSessionConfiguration *configuration = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    configuration.timeoutIntervalForRequest = 40;
    configuration.timeoutIntervalForResource = 45;
    configuration.HTTPShouldSetCookies = NO;
    configuration.URLCache = nil;
    configuration.URLCredentialStorage = nil;
    self.busy = YES;
    self.activePin = pin;
    self.connectionFailure = nil;
    for (UIButton *button in self.actions) { button.enabled = NO; }
    self.status.text = @"Aguardando agente…\nParar/reiniciar aguarda a gravação do mundo.";
    self.session = [NSURLSession sessionWithConfiguration:configuration delegate:self delegateQueue:nil];
    NSURLSession *session = self.session;
    __weak AetherisPanel *weakSelf = self;
    [[session dataTaskWithRequest:request completionHandler:^(NSData *data, NSURLResponse *response, NSError *error) {
        // The agent emits only a small JSON document. Never display response bodies as logs.
        NSDictionary *payload = nil;
        if (data.length <= 4096 && data.length) {
            id decoded = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
            if ([decoded isKindOfClass:NSDictionary.class]) { payload = decoded; }
        }
        NSInteger code = [response isKindOfClass:NSHTTPURLResponse.class] ? ((NSHTTPURLResponse *)response).statusCode : 0;
        NSError *failure = self.connectionFailure ?: error;
        dispatch_async(dispatch_get_main_queue(), ^{
            AetherisPanel *panel = weakSelf;
            panel.busy = NO;
            for (UIButton *button in panel.actions) { button.enabled = YES; }
            if (failure) {
                panel.status.text = AEConnectionFailure(failure);
            } else if (code == 401) {
                panel.status.text = @"Token recusado pelo agente. Configure a conexão.";
            } else if (code == 409) {
                panel.status.text = @"Agente ocupado ou desligamento incompleto. Consulte o estado e o log no PC.";
            } else if (code != 200 || !payload || ![payload[@"state"] isKindOfClass:NSString.class]) {
                panel.status.text = @"Resposta inesperada do agente. Confira o endereço configurado.";
            } else if ([payload[@"state"] isEqualToString:@"running"]) {
                id ready = payload[@"ready_for_login"];
                panel.status.text = [ready isKindOfClass:NSNumber.class] ?
                    ([ready boolValue] ? @"Processo ativo\nPronto para login." : @"Processo ativo\nLogin ainda não está pronto.") :
                    @"Processo ativo\nProntidão de login não conferida.";
            } else if ([payload[@"state"] isEqualToString:@"stopped"]) {
                panel.status.text = @"Servidor desligado.\nToque em Iniciar para executar.";
            } else {
                panel.status.text = @"Estado desconhecido. Confira o agente no PC.";
            }
            panel.session = nil;
        });
        [session finishTasksAndInvalidate];
    }] resume];
}

- (void)URLSession:(NSURLSession *)session didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
 completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completion {
    (void)session;
    if (![challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust]) {
        completion(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
        return;
    }
    SecTrustRef trust = challenge.protectionSpace.serverTrust;
    SecCertificateRef certificate = trust ? SecTrustGetCertificateAtIndex(trust, 0) : NULL;
    NSData *der = certificate ? CFBridgingRelease(SecCertificateCopyData(certificate)) : nil;
    unsigned char digest[CC_SHA256_DIGEST_LENGTH];
    if (!der.length || der.length > UINT32_MAX) {
        completion(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
        return;
    }
    CC_SHA256(der.bytes, (CC_LONG)der.length, digest);
    NSMutableString *fingerprint = [NSMutableString stringWithCapacity:64];
    for (NSUInteger index = 0; index < sizeof(digest); index++) { [fingerprint appendFormat:@"%02x", digest[index]]; }
    if ([fingerprint isEqualToString:self.activePin]) {
        completion(NSURLSessionAuthChallengeUseCredential, [NSURLCredential credentialForTrust:trust]);
    } else {
        self.connectionFailure = AEPinMismatch();
        completion(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
    }
}

- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
 willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
 completionHandler:(void (^)(NSURLRequest *))completion {
    (void)session; (void)task; (void)response; (void)request;
    completion(nil);  // Never forward the token to another URL.
}
@end

__attribute__((constructor)) static void AetherisPanelLoad(void) {
    dispatch_async(dispatch_get_main_queue(), ^{
        static AetherisPanel *panel;
        panel = [AetherisPanel new];
        [panel install];
    });
}
