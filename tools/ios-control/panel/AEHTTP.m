#import "AEHTTP.h"
#import <Security/Security.h>
#import <CommonCrypto/CommonDigest.h>

@interface AEHTTPTask : NSObject <NSURLSessionDelegate, NSURLSessionTaskDelegate, NSURLSessionDataDelegate>
@property(nonatomic, strong) NSURLSession *session;
@property(nonatomic, strong) NSMutableData *received;
@property(nonatomic, strong) NSHTTPURLResponse *response;
@property(nonatomic, strong) NSError *failure;
@property(nonatomic, copy) NSString *pin;
@property(nonatomic, copy) AEReply completion;
@end

static NSError *AEError(NSString *description) {
    return [NSError errorWithDomain:@"AetherisControl" code:1
                           userInfo:@{NSLocalizedDescriptionKey: description}];
}

NSError *AEPinMismatch(void) {
    return [NSError errorWithDomain:@"AetherisControl" code:2 userInfo:nil];
}

NSString *AEConnectionFailure(NSError *error) {
    if ([error.domain isEqualToString:@"AetherisControl"] && error.code == 2) {
        return @"SHA-256 não corresponde ao certificado do agente. Confira o terceiro campo; ele não é o token.";
    }
    if ([error.domain isEqualToString:@"NSURLErrorDomain"]) {
        NSString *detail;
        switch (error.code) {
            case NSURLErrorCannotFindHost:
                detail = @"Endereço não encontrado. Confira o IP ou hostname do agente."; break;
            case NSURLErrorCannotConnectToHost:
                detail = @"Não conectou ao agente. Confira processo ativo e porta TCP 9443."; break;
            case NSURLErrorTimedOut:
                detail = @"Conexão expirou. Confira endereço, firewall TCP 9443 e agente."; break;
            case NSURLErrorNotConnectedToInternet:
                detail = @"Rede indisponível para o aplicativo. Confira conexão e permissões do iOS."; break;
            case NSURLErrorAppTransportSecurityRequiresSecureConnection:
                detail = @"iOS bloqueou a conexão por ATS. Confira HTTPS e certificado confiável; mantenha ATS ativo."; break;
            case NSURLErrorServerCertificateUntrusted:
            case NSURLErrorServerCertificateHasUnknownRoot:
                detail = @"Certificado não confiável. Confira a confiança do perfil Aetheris no iOS."; break;
            case NSURLErrorServerCertificateHasBadDate:
            case NSURLErrorServerCertificateNotYetValid:
                detail = @"Validade do certificado recusada. Confira relógios e datas do certificado."; break;
            case NSURLErrorSecureConnectionFailed:
                detail = @"TLS falhou. Confira certificado, IP/SAN, validade e agente HTTPS."; break;
            case NSURLErrorCancelled:
                detail = @"Solicitação cancelada. Consulte o estado antes de repetir a operação."; break;
            default:
                detail = @"Conexão não confirmada. Confira IP, certificado, rede e agente."; break;
        }
        return [NSString stringWithFormat:@"%@ [%ld]", detail, (long)error.code];
    }
    // Do not display NSError.userInfo or URLs: they can contain credentials.
    return @"Conexão não confirmada. Confira a configuração e os limites no guia.";
}

NSString *AEFailure(NSData *data, NSHTTPURLResponse *response, NSError *error) {
    if (error) { return AEConnectionFailure(error); }
    if (response.statusCode >= 200 && response.statusCode < 300) { return nil; }
    NSDictionary *messages = @{
        @"unauthorized": @"Token recusado. Configure a conexão.",
        @"stop_server_before_changing_files": @"Pare o servidor antes de alterar arquivos.",
        @"destination_exists": @"Esse nome já existe. Escolha outro ou edite o arquivo existente.",
        @"file_changed_refresh_before_saving": @"O arquivo mudou no PC. Reabra a versão atual antes de salvar.",
        @"file_changed_refresh_before_removing": @"O arquivo mudou no PC. Atualize antes de remover.",
        @"action_in_progress": @"Há outra operação em andamento. Consulte o estado.",
        @"server_not_running": @"O servidor está desligado.",
        @"server_stopping": @"O servidor está sendo desligado.",
        @"console_queue_busy": @"Aguarde a fila de comandos antes de enviar novamente.",
        @"shutdown_timeout_process_preserved": @"O desligamento não terminou. O processo foi preservado; confira o PC.",
        @"invalid_path": @"Nome/caminho inválido. Use nomes simples, sem barras ou '..'.",
        @"links_not_allowed": @"Links de arquivos e pastas não são permitidos.",
        @"archive_limit_exceeded": @"ZIP acima do limite de 2048 entradas ou 128 MiB descompactados.",
        @"file_too_large_or_length_missing": @"Arquivo acima do limite de 32 MiB.",
        @"invalid_or_unsupported_zip": @"ZIP inválido ou não suportado.",
        @"unsafe_or_duplicate_archive_entry": @"ZIP contém links, nomes duplicados ou entradas não permitidas.",
        @"local_filesystem_error_check_paths_and_permissions": @"Confira a pasta, permissões e espaço no PC. Pastas só podem ser removidas quando vazias."
    };
    id json = data.length < 8192 ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
    NSString *code = [json isKindOfClass:NSDictionary.class] && [json[@"error"] isKindOfClass:NSString.class] ? json[@"error"] : nil;
    return messages[code ?: @""] ?: @"A operação foi recusada pelo agente. Atualize o estado e confira os limites no guia.";
}

void AERequest(NSString *method, NSString *path, NSDictionary<NSString *, NSString *> *query,
               NSData *body, NSString *etag, AEReply completion) {
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    NSString *endpoint = [defaults stringForKey:@"AetherisControlEndpoint"];
    NSString *pin = [defaults stringForKey:@"AetherisControlCertificateSHA256"];
    NSDictionary *key = @{(__bridge id)kSecClass: (__bridge id)kSecClassGenericPassword,
                          (__bridge id)kSecAttrService: @"br.aetheris.test-control",
                          (__bridge id)kSecAttrAccount: @"agent-token",
                          (__bridge id)kSecReturnData: @YES};
    CFTypeRef result = NULL;
    OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)key, &result);
    NSData *secret = result ? CFBridgingRelease(result) : nil;
    NSString *token = status == errSecSuccess ? [[NSString alloc] initWithData:secret encoding:NSUTF8StringEncoding] : nil;
    NSURLComponents *url = endpoint.length ? [NSURLComponents componentsWithString:endpoint] : nil;
    if (![url.scheme.lowercaseString isEqualToString:@"https"] || !url.host.length || !url.URL ||
        url.user || url.password || url.query || url.fragment || pin.length != 64 || !token.length ||
        ![path hasPrefix:@"/v1/"] || body.length > 32 * 1024 * 1024) {
        dispatch_async(dispatch_get_main_queue(), ^{ completion(nil, nil, AEError(@"Configure a conexão e respeite o limite de 32 MiB.")); });
        return;
    }
    url.path = path;
    NSMutableArray *items = [NSMutableArray array];
    for (NSString *name in query) { [items addObject:[NSURLQueryItem queryItemWithName:name value:query[name]]]; }
    url.queryItems = items.count ? items : nil;
    NSMutableURLRequest *request = [NSMutableURLRequest requestWithURL:url.URL];
    request.HTTPMethod = method;
    request.HTTPBody = body;
    [request setValue:[@"Bearer " stringByAppendingString:token] forHTTPHeaderField:@"Authorization"];
    if (etag) { [request setValue:etag forHTTPHeaderField:@"If-Match"]; }
    if ([method isEqualToString:@"POST"]) {
        [request setValue:@"application/json" forHTTPHeaderField:@"Content-Type"];
        [request setValue:[NSString stringWithFormat:@"%lu", (unsigned long)body.length] forHTTPHeaderField:@"Content-Length"];
    } else if ([method isEqualToString:@"PUT"]) {
        [request setValue:@"application/octet-stream" forHTTPHeaderField:@"Content-Type"];
        [request setValue:[NSString stringWithFormat:@"%lu", (unsigned long)body.length] forHTTPHeaderField:@"Content-Length"];
    }
    AEHTTPTask *task = [AEHTTPTask new];
    task.pin = pin;
    task.completion = completion;
    task.received = [NSMutableData data];
    NSURLSessionConfiguration *configuration = NSURLSessionConfiguration.ephemeralSessionConfiguration;
    configuration.timeoutIntervalForRequest = 40;
    configuration.timeoutIntervalForResource = 60;
    configuration.HTTPShouldSetCookies = NO;
    configuration.URLCache = nil;
    configuration.URLCredentialStorage = nil;
    task.session = [NSURLSession sessionWithConfiguration:configuration delegate:task delegateQueue:nil];
    [[task.session dataTaskWithRequest:request] resume];
}

@implementation AEHTTPTask
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task
 didReceiveResponse:(NSURLResponse *)response completionHandler:(void (^)(NSURLSessionResponseDisposition))completion {
    (void)session; (void)task;
    if (![response isKindOfClass:NSHTTPURLResponse.class] || response.expectedContentLength > 32 * 1024 * 1024) {
        self.failure = AEError(@"Resposta excede o limite de 32 MiB.");
        completion(NSURLSessionResponseCancel);
        return;
    }
    self.response = (NSHTTPURLResponse *)response;
    completion(NSURLSessionResponseAllow);
}
- (void)URLSession:(NSURLSession *)session dataTask:(NSURLSessionDataTask *)task didReceiveData:(NSData *)data {
    (void)session;
    if (self.received.length + data.length > 32 * 1024 * 1024) {
        self.failure = AEError(@"Resposta excede o limite de 32 MiB.");
        [task cancel];
    } else { [self.received appendData:data]; }
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    (void)task;
    AEReply callback = self.completion;
    NSData *data = [self.received copy];
    NSHTTPURLResponse *response = self.response;
    NSError *failure = self.failure ?: error;
    self.completion = nil;
    [session finishTasksAndInvalidate];
    self.session = nil;
    dispatch_async(dispatch_get_main_queue(), ^{ if (callback) { callback(data, response, failure); } });
}
- (void)URLSession:(NSURLSession *)session didReceiveChallenge:(NSURLAuthenticationChallenge *)challenge
 completionHandler:(void (^)(NSURLSessionAuthChallengeDisposition, NSURLCredential *))completion {
    (void)session;
    SecTrustRef trust = challenge.protectionSpace.serverTrust;
    SecCertificateRef certificate = trust ? SecTrustGetCertificateAtIndex(trust, 0) : NULL;
    NSData *der = certificate ? CFBridgingRelease(SecCertificateCopyData(certificate)) : nil;
    if (![challenge.protectionSpace.authenticationMethod isEqualToString:NSURLAuthenticationMethodServerTrust] || !der.length || der.length > UINT32_MAX) {
        completion(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
        return;
    }
    unsigned char digest[CC_SHA256_DIGEST_LENGTH];
    CC_SHA256(der.bytes, (CC_LONG)der.length, digest);
    NSMutableString *fingerprint = [NSMutableString stringWithCapacity:64];
    for (NSUInteger index = 0; index < sizeof(digest); index++) { [fingerprint appendFormat:@"%02x", digest[index]]; }
    if ([fingerprint isEqualToString:self.pin]) {
        completion(NSURLSessionAuthChallengeUseCredential, [NSURLCredential credentialForTrust:trust]);
    } else {
        self.failure = AEPinMismatch();
        completion(NSURLSessionAuthChallengeCancelAuthenticationChallenge, nil);
    }
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task
 willPerformHTTPRedirection:(NSHTTPURLResponse *)response newRequest:(NSURLRequest *)request
 completionHandler:(void (^)(NSURLRequest *))completion {
    (void)session; (void)task; (void)response; (void)request;
    completion(nil);
}
@end
