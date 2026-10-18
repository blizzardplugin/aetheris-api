#import "AEManagers.h"
#import "AEHTTP.h"

static void AENotice(UIViewController *owner, NSString *text) {
    if (!owner.view.window || owner.presentedViewController) { return; }
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:@"Aetheris" message:text
        preferredStyle:UIAlertControllerStyleAlert];
    [alert addAction:[UIAlertAction actionWithTitle:@"OK" style:UIAlertActionStyleDefault handler:nil]];
    [owner presentViewController:alert animated:YES completion:nil];
}

static NSDictionary *AEObject(NSData *data) {
    if (!data.length) { return nil; }
    id object = [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL];
    return [object isKindOfClass:NSDictionary.class] ? object : nil;
}

static NSString *AEDigest(NSHTTPURLResponse *response) {
    for (NSString *key in response.allHeaderFields) {
        if ([key caseInsensitiveCompare:@"ETag"] == NSOrderedSame) {
            NSString *value = [response.allHeaderFields[key] description];
            return [value stringByTrimmingCharactersInSet:[NSCharacterSet characterSetWithCharactersInString:@"\""]];
        }
    }
    return nil;
}

static void AEJSON(NSString *path, NSDictionary *payload, AEReply reply) {
    NSData *body = [NSJSONSerialization dataWithJSONObject:payload options:0 error:NULL];
    AERequest(@"POST", path, nil, body, nil, reply);
}

@interface AETextEditor : UIViewController
@property(nonatomic, copy) NSString *folder;
@property(nonatomic, copy) NSString *path;
@property(nonatomic, copy) NSString *digest;
@property(nonatomic, copy) NSString *initialText;
@property(nonatomic, strong) UITextView *text;
@property(nonatomic) BOOL busy;
@end

@implementation AETextEditor
- (void)viewDidLoad {
    [super viewDidLoad];
    self.view.backgroundColor = UIColor.whiteColor;
    self.title = self.path.lastPathComponent;
    self.text = [[UITextView alloc] initWithFrame:self.view.bounds];
    self.text.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
    self.text.font = [UIFont monospacedDigitSystemFontOfSize:14 weight:UIFontWeightRegular];
    self.text.autocapitalizationType = UITextAutocapitalizationTypeNone;
    self.text.autocorrectionType = UITextAutocorrectionTypeNo;
    self.text.smartQuotesType = UITextSmartQuotesTypeNo;
    self.text.smartDashesType = UITextSmartDashesTypeNo;
    self.text.text = self.initialText;
    [self.view addSubview:self.text];
    self.navigationItem.prompt = @"Salva somente com o servidor parado";
    self.navigationItem.rightBarButtonItem = [[UIBarButtonItem alloc] initWithTitle:@"Salvar"
        style:UIBarButtonItemStyleDone target:self action:@selector(save)];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(keyboard:) name:UIKeyboardWillChangeFrameNotification object:nil];
}
- (void)dealloc { [NSNotificationCenter.defaultCenter removeObserver:self]; }
- (void)keyboard:(NSNotification *)notification {
    NSValue *value = notification.userInfo[UIKeyboardFrameEndUserInfoKey];
    CGRect frame = [self.view convertRect:value.CGRectValue fromView:nil];
    CGFloat overlap = MAX(0, CGRectGetMaxY(self.view.bounds) - CGRectGetMinY(frame));
    self.additionalSafeAreaInsets = UIEdgeInsetsMake(0, 0, MAX(0, overlap - self.view.window.safeAreaInsets.bottom), 0);
    [self.view setNeedsLayout];
}
- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    self.text.frame = UIEdgeInsetsInsetRect(self.view.bounds, self.view.safeAreaInsets);
}
- (void)save {
    if (self.busy) { return; }
    NSData *data = [self.text.text dataUsingEncoding:NSUTF8StringEncoding];
    if (data.length > 256 * 1024) { AENotice(self, @"O editor é limitado a 256 KiB. Use envio de arquivo para tamanhos maiores."); return; }
    self.busy = YES;
    self.navigationItem.rightBarButtonItem.enabled = NO;
    AERequest(@"PUT", @"/v1/file", @{@"root": self.folder, @"path": self.path}, data, self.digest,
        ^(NSData *body, NSHTTPURLResponse *response, NSError *error) {
            self.busy = NO;
            self.navigationItem.rightBarButtonItem.enabled = YES;
            NSString *failure = AEFailure(body, response, error);
            if (failure) { AENotice(self, failure); return; }
            NSString *digest = AEObject(body)[@"sha256"];
            if ([digest isKindOfClass:NSString.class]) { self.digest = digest; }
            self.navigationItem.prompt = @"Arquivo salvo no PC/VPS";
        });
}
@end

@interface AEFiles : UITableViewController <UIDocumentPickerDelegate>
@property(nonatomic, copy) NSString *folder;
@property(nonatomic, copy) NSString *path;
@property(nonatomic, strong) NSArray *entries;
@property(nonatomic) BOOL busy;
@property(nonatomic) BOOL importZIP;
@end

@implementation AEFiles
- (void)viewDidLoad {
    [super viewDidLoad];
    self.entries = @[];
    self.path = self.path ?: @"";
    self.title = self.folder ? (self.path.length ? self.path.lastPathComponent : self.folder) : @"Pastas do servidor";
    self.navigationItem.prompt = @"Alterações exigem servidor parado";
    if (!self.folder) {
        self.navigationItem.leftBarButtonItem = [[UIBarButtonItem alloc] initWithTitle:@"Fechar"
            style:UIBarButtonItemStylePlain target:self action:@selector(close)];
    }
    UIBarButtonItem *refresh = [[UIBarButtonItem alloc] initWithBarButtonSystemItem:UIBarButtonSystemItemRefresh
        target:self action:@selector(refresh)];
    UIBarButtonItem *add = [[UIBarButtonItem alloc] initWithBarButtonSystemItem:UIBarButtonSystemItemAdd
        target:self action:@selector(add)];
    self.navigationItem.rightBarButtonItems = self.folder ? @[add, refresh] : @[refresh];
}
- (void)viewWillAppear:(BOOL)animated { [super viewWillAppear:animated]; [self refresh]; }
- (void)close { [self dismissViewControllerAnimated:YES completion:nil]; }
- (NSString *)child:(NSString *)name {
    return self.path.length ? [self.path stringByAppendingFormat:@"/%@", name] : name;
}
- (NSDictionary *)query:(NSString *)path { return @{@"root": self.folder, @"path": path}; }
- (void)refresh {
    if (self.busy) { return; }
    self.busy = YES;
    AERequest(@"GET", self.folder ? @"/v1/files" : @"/v1/folders",
        self.folder ? [self query:self.path] : nil, nil, nil,
        ^(NSData *data, NSHTTPURLResponse *response, NSError *error) {
            self.busy = NO;
            NSString *failure = AEFailure(data, response, error);
            if (failure) { self.navigationItem.prompt = failure; return; }
            NSDictionary *object = AEObject(data);
            id entries = object[self.folder ? @"entries" : @"folders"];
            if (![entries isKindOfClass:NSArray.class]) { self.navigationItem.prompt = @"Resposta inesperada"; return; }
            self.entries = entries;
            self.navigationItem.prompt = [object[@"truncated"] boolValue] ?
                @"Listagem limitada a 256 entradas" : @"Alterações exigem servidor parado";
            [self.tableView reloadData];
        });
}
- (NSInteger)tableView:(UITableView *)tableView numberOfRowsInSection:(NSInteger)section {
    (void)tableView; (void)section; return (NSInteger)self.entries.count;
}
- (UITableViewCell *)tableView:(UITableView *)tableView cellForRowAtIndexPath:(NSIndexPath *)index {
    UITableViewCell *cell = [tableView dequeueReusableCellWithIdentifier:@"file"];
    if (!cell) { cell = [[UITableViewCell alloc] initWithStyle:UITableViewCellStyleSubtitle reuseIdentifier:@"file"]; }
    id entry = self.entries[(NSUInteger)index.row];
    if (!self.folder) {
        cell.textLabel.text = [entry isKindOfClass:NSString.class] ? entry : @"?";
        cell.detailTextLabel.text = @"Pasta configurada no agente";
        cell.accessoryType = UITableViewCellAccessoryDisclosureIndicator;
    } else if ([entry isKindOfClass:NSDictionary.class]) {
        cell.textLabel.text = entry[@"name"];
        BOOL directory = [entry[@"directory"] boolValue];
        cell.detailTextLabel.text = directory ? @"Pasta" : [NSString stringWithFormat:@"%@ bytes", entry[@"size"]];
        cell.accessoryType = directory ? UITableViewCellAccessoryDisclosureIndicator : UITableViewCellAccessoryNone;
    }
    return cell;
}
- (void)tableView:(UITableView *)tableView didSelectRowAtIndexPath:(NSIndexPath *)index {
    [tableView deselectRowAtIndexPath:index animated:YES];
    if (self.busy) { return; }
    id entry = self.entries[(NSUInteger)index.row];
    if (!self.folder || [entry[@"directory"] boolValue]) {
        AEFiles *next = [[AEFiles alloc] initWithStyle:UITableViewStylePlain];
        next.folder = self.folder ?: entry;
        next.path = self.folder ? [self child:entry[@"name"]] : @"";
        [self.navigationController pushViewController:next animated:YES];
    } else { [self fileMenu:entry]; }
}
- (UISwipeActionsConfiguration *)tableView:(UITableView *)tableView trailingSwipeActionsConfigurationForRowAtIndexPath:(NSIndexPath *)index {
    (void)tableView;
    if (!self.folder || self.busy) { return nil; }
    NSDictionary *entry = self.entries[(NSUInteger)index.row];
    UIContextualAction *action = [UIContextualAction contextualActionWithStyle:UIContextualActionStyleNormal title:@"Opções"
        handler:^(UIContextualAction *item, UIView *source, void (^done)(BOOL)) {
            (void)item; (void)source;
            done(YES);
            if ([entry[@"directory"] boolValue]) { [self directoryMenu:entry]; } else { [self fileMenu:entry]; }
        }];
    return [UISwipeActionsConfiguration configurationWithActions:@[action]];
}
- (void)directoryMenu:(NSDictionary *)entry {
    NSString *name = entry[@"name"];
    UIAlertController *menu = [self menu:name];
    [menu addAction:[UIAlertAction actionWithTitle:@"Renomear pasta" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        [self askName:@"Renomear pasta" initial:name completion:^(NSString *destination) {
            [self change:@"rename" payload:@{@"root": self.folder, @"path": [self child:name], @"destination": [self child:destination]}];
        }];
    }]];
    [menu addAction:[UIAlertAction actionWithTitle:@"Remover pasta vazia" style:UIAlertActionStyleDestructive handler:^(UIAlertAction *action) {
        (void)action; [self change:@"remove" payload:[self query:[self child:name]]];
    }]];
    [self presentViewController:menu animated:YES completion:nil];
}
- (UIAlertController *)menu:(NSString *)title {
    UIAlertController *menu = [UIAlertController alertControllerWithTitle:title message:nil preferredStyle:UIAlertControllerStyleActionSheet];
    menu.popoverPresentationController.sourceView = self.view;
    menu.popoverPresentationController.sourceRect = CGRectMake(self.view.bounds.size.width / 2, 80, 1, 1);
    [menu addAction:[UIAlertAction actionWithTitle:@"Cancelar" style:UIAlertActionStyleCancel handler:nil]];
    return menu;
}
- (void)askName:(NSString *)title initial:(NSString *)initial completion:(void (^)(NSString *))completion {
    UIAlertController *alert = [UIAlertController alertControllerWithTitle:title message:@"Nome simples, sem barras. A pasta de destino deve existir."
        preferredStyle:UIAlertControllerStyleAlert];
    [alert addTextFieldWithConfigurationHandler:^(UITextField *field) {
        field.text = initial;
        field.autocorrectionType = UITextAutocorrectionTypeNo;
        field.autocapitalizationType = UITextAutocapitalizationTypeNone;
    }];
    [alert addAction:[UIAlertAction actionWithTitle:@"Cancelar" style:UIAlertActionStyleCancel handler:nil]];
    __weak UIAlertController *weakAlert = alert;
    [alert addAction:[UIAlertAction actionWithTitle:@"Continuar" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        NSString *name = [weakAlert.textFields.firstObject.text stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
        if (!name.length || [name containsString:@"/"] || [name containsString:@"\\"]) {
            self.navigationItem.prompt = @"Nome inválido"; return;
        }
        completion(name);
    }]];
    [self presentViewController:alert animated:YES completion:nil];
}
- (void)change:(NSString *)operation payload:(NSDictionary *)payload {
    if (self.busy) { return; }
    self.busy = YES;
    AEJSON([@"/v1/files/" stringByAppendingString:operation], payload,
        ^(NSData *body, NSHTTPURLResponse *response, NSError *error) {
            self.busy = NO;
            NSString *failure = AEFailure(body, response, error);
            if (failure) { AENotice(self, failure); } else { [self refresh]; }
        });
}
- (void)add {
    if (self.busy) { return; }
    UIAlertController *menu = [self menu:@"Adicionar ao PC/VPS"];
    [menu addAction:[UIAlertAction actionWithTitle:@"Criar pasta" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        [self askName:@"Nova pasta" initial:@"" completion:^(NSString *name) {
            [self change:@"mkdir" payload:[self query:[self child:name]]];
        }];
    }]];
    [menu addAction:[UIAlertAction actionWithTitle:@"Enviar arquivo" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action; [self pick:NO];
    }]];
    [menu addAction:[UIAlertAction actionWithTitle:@"Importar ZIP em pasta nova" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action; [self pick:YES];
    }]];
    [self presentViewController:menu animated:YES completion:nil];
}
- (void)pick:(BOOL)zip {
    self.importZIP = zip;
    UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
        initWithDocumentTypes:zip ? @[@"public.zip-archive"] : @[@"public.item"] inMode:UIDocumentPickerModeImport];
    picker.delegate = self;
    picker.allowsMultipleSelection = NO;
    [self presentViewController:picker animated:YES completion:nil];
}
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *url = urls.firstObject;
    if (!url || self.busy) { return; }
    BOOL scope = [url startAccessingSecurityScopedResource];
    NSNumber *size = nil;
    [url getResourceValue:&size forKey:NSURLFileSizeKey error:NULL];
    NSData *data = size && size.unsignedLongLongValue <= 32 * 1024 * 1024 ?
        [NSData dataWithContentsOfURL:url options:0 error:NULL] : nil;
    if (scope) { [url stopAccessingSecurityScopedResource]; }
    if (!data || data.length > 32 * 1024 * 1024) {
        self.navigationItem.prompt = @"Arquivo indisponível ou acima de 32 MiB"; return;
    }
    BOOL archive = self.importZIP;
    NSString *initial = archive ? url.lastPathComponent.stringByDeletingPathExtension : url.lastPathComponent;
    // Picker dismissal finishes before presenting the filename dialog.
    [controller dismissViewControllerAnimated:YES completion:^{
        [self askName:archive ? @"Nome da pasta nova" : @"Nome do arquivo" initial:initial completion:^(NSString *name) {
            self.busy = YES;
            self.navigationItem.prompt = @"Enviando…";
            AERequest(@"PUT", archive ? @"/v1/archive" : @"/v1/file", [self query:[self child:name]], data, nil,
                ^(NSData *body, NSHTTPURLResponse *response, NSError *error) {
                    self.busy = NO;
                    NSString *failure = AEFailure(body, response, error);
                    if (failure) { AENotice(self, failure); } else { [self refresh]; }
                });
        }];
    }];
}
- (void)fetch:(NSString *)name completion:(void (^)(NSData *, NSString *))completion {
    self.busy = YES;
    AERequest(@"GET", @"/v1/file", [self query:[self child:name]], nil, nil,
        ^(NSData *body, NSHTTPURLResponse *response, NSError *error) {
            self.busy = NO;
            NSString *failure = AEFailure(body, response, error);
            if (failure) { AENotice(self, failure); return; }
            NSString *digest = AEDigest(response);
            if (digest.length != 64) { AENotice(self, @"Arquivo sem SHA-256 válido."); return; }
            completion(body, digest);
        });
}
- (void)fileMenu:(NSDictionary *)entry {
    NSString *name = entry[@"name"];
    UIAlertController *menu = [self menu:name];
    [menu addAction:[UIAlertAction actionWithTitle:@"Editar texto UTF-8" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        if ([entry[@"size"] unsignedLongLongValue] > 256 * 1024) { AENotice(self, @"Editor limitado a 256 KiB."); return; }
        [self fetch:name completion:^(NSData *data, NSString *digest) {
            NSString *text = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
            if (!text || [text rangeOfString:[NSString stringWithFormat:@"%C", (unichar)0]].location != NSNotFound) {
                AENotice(self, @"Esse arquivo não é texto UTF-8. Use baixar/enviar."); return;
            }
            AETextEditor *editor = [AETextEditor new];
            editor.folder = self.folder;
            editor.path = [self child:name];
            editor.digest = digest;
            editor.initialText = text;
            [self.navigationController pushViewController:editor animated:YES];
        }];
    }]];
    [menu addAction:[UIAlertAction actionWithTitle:@"Baixar para Arquivos" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        [self fetch:name completion:^(NSData *data, NSString *digest) {
            (void)digest;
            NSURL *directory = [[NSURL fileURLWithPath:NSTemporaryDirectory() isDirectory:YES]
                URLByAppendingPathComponent:NSUUID.UUID.UUIDString isDirectory:YES];
            if (![NSFileManager.defaultManager createDirectoryAtURL:directory withIntermediateDirectories:YES attributes:nil error:NULL]) {
                AENotice(self, @"Não foi possível preparar o download no iPhone."); return;
            }
            NSURL *file = [directory URLByAppendingPathComponent:name];
            if (![data writeToURL:file options:NSDataWritingAtomic error:NULL]) {
                AENotice(self, @"Falha ao salvar arquivo temporário."); return;
            }
            UIDocumentPickerViewController *picker = [[UIDocumentPickerViewController alloc]
                initWithURL:file inMode:UIDocumentPickerModeExportToService];
            [self presentViewController:picker animated:YES completion:nil];
        }];
    }]];
    [menu addAction:[UIAlertAction actionWithTitle:@"Renomear" style:UIAlertActionStyleDefault handler:^(UIAlertAction *action) {
        (void)action;
        [self askName:@"Renomear arquivo" initial:name completion:^(NSString *destination) {
            [self change:@"rename" payload:@{@"root": self.folder, @"path": [self child:name], @"destination": [self child:destination]}];
        }];
    }]];
    [menu addAction:[UIAlertAction actionWithTitle:@"Remover arquivo" style:UIAlertActionStyleDestructive handler:^(UIAlertAction *action) {
        (void)action;
        [self fetch:name completion:^(NSData *data, NSString *digest) {
            (void)data;
            UIAlertController *confirm = [UIAlertController alertControllerWithTitle:@"Remover arquivo?" message:name preferredStyle:UIAlertControllerStyleAlert];
            [confirm addAction:[UIAlertAction actionWithTitle:@"Cancelar" style:UIAlertActionStyleCancel handler:nil]];
            [confirm addAction:[UIAlertAction actionWithTitle:@"Remover" style:UIAlertActionStyleDestructive handler:^(UIAlertAction *yes) {
                (void)yes;
                [self change:@"remove" payload:@{@"root": self.folder, @"path": [self child:name], @"sha256": digest}];
            }]];
            [self presentViewController:confirm animated:YES completion:nil];
        }];
    }]];
    [self presentViewController:menu animated:YES completion:nil];
}
@end

@interface AEChat : UIViewController <UITextFieldDelegate>
@property(nonatomic, strong) UITextView *output;
@property(nonatomic, strong) UITextField *input;
@property(nonatomic, strong) UISegmentedControl *mode;
@property(nonatomic, strong) UIButton *send;
@property(nonatomic, strong) NSMutableArray *records;
@property(nonatomic, strong) NSNumber *offset;
@property(nonatomic, strong) NSTimer *timer;
@property(nonatomic) BOOL fetching;
@property(nonatomic) BOOL sending;
@end

@implementation AEChat
- (void)viewDidLoad {
    [super viewDidLoad];
    self.title = @"Chat e console";
    self.view.backgroundColor = UIColor.whiteColor;
    self.records = [NSMutableArray array];
    self.mode = [[UISegmentedControl alloc] initWithItems:@[@"Chat público", @"Console"]];
    self.mode.selectedSegmentIndex = 0;
    [self.mode addTarget:self action:@selector(render) forControlEvents:UIControlEventValueChanged];
    self.output = [UITextView new];
    self.output.editable = NO;
    self.output.font = [UIFont systemFontOfSize:13];
    self.input = [UITextField new];
    self.input.borderStyle = UITextBorderStyleRoundedRect;
    self.input.delegate = self;
    self.input.autocorrectionType = UITextAutocorrectionTypeNo;
    self.input.autocapitalizationType = UITextAutocapitalizationTypeNone;
    self.input.returnKeyType = UIReturnKeySend;
    self.send = [UIButton buttonWithType:UIButtonTypeSystem];
    [self.send setTitle:@"Enviar" forState:UIControlStateNormal];
    [self.send addTarget:self action:@selector(submit) forControlEvents:UIControlEventTouchUpInside];
    for (UIView *view in @[self.mode, self.output, self.input, self.send]) { [self.view addSubview:view]; }
    self.navigationItem.leftBarButtonItem = [[UIBarButtonItem alloc] initWithTitle:@"Fechar"
        style:UIBarButtonItemStylePlain target:self action:@selector(close)];
    self.navigationItem.rightBarButtonItem = [[UIBarButtonItem alloc] initWithBarButtonSystemItem:UIBarButtonSystemItemRefresh
        target:self action:@selector(refresh)];
    [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(keyboard:) name:UIKeyboardWillChangeFrameNotification object:nil];
    [self render];
}
- (void)viewWillAppear:(BOOL)animated {
    [super viewWillAppear:animated];
    [self refresh];
    self.timer = [NSTimer scheduledTimerWithTimeInterval:2 target:self selector:@selector(refresh) userInfo:nil repeats:YES];
}
- (void)viewWillDisappear:(BOOL)animated {
    [super viewWillDisappear:animated];
    [self.timer invalidate]; self.timer = nil;
}
- (void)dealloc { [NSNotificationCenter.defaultCenter removeObserver:self]; }
- (void)close { [self dismissViewControllerAnimated:YES completion:nil]; }
- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGRect area = UIEdgeInsetsInsetRect(self.view.bounds, self.view.safeAreaInsets);
    CGFloat width = area.size.width - 24;
    self.mode.frame = CGRectMake(area.origin.x + 12, area.origin.y + 6, width, 32);
    self.input.frame = CGRectMake(area.origin.x + 12, CGRectGetMaxY(area) - 46, width - 70, 38);
    self.send.frame = CGRectMake(CGRectGetMaxX(area) - 76, CGRectGetMaxY(area) - 46, 64, 38);
    self.output.frame = CGRectMake(area.origin.x + 12, area.origin.y + 44, width, MAX(40, area.size.height - 98));
}
- (void)keyboard:(NSNotification *)notification {
    NSValue *value = notification.userInfo[UIKeyboardFrameEndUserInfoKey];
    CGRect frame = [self.view convertRect:value.CGRectValue fromView:nil];
    CGFloat overlap = MAX(0, CGRectGetMaxY(self.view.bounds) - CGRectGetMinY(frame));
    self.additionalSafeAreaInsets = UIEdgeInsetsMake(0, 0, MAX(0, overlap - self.view.window.safeAreaInsets.bottom), 0);
    [self.view setNeedsLayout];
}
- (BOOL)textFieldShouldReturn:(UITextField *)textField { (void)textField; [self submit]; return NO; }
- (void)render {
    BOOL chat = self.mode.selectedSegmentIndex == 0;
    self.input.placeholder = chat ? @"Mensagem aos jogadores" : @"Comando administrativo (sem /)";
    NSMutableString *text = [NSMutableString string];
    for (NSDictionary *record in self.records) {
        BOOL player = [record[@"kind"] isEqualToString:@"chat"];
        if (chat && !player) { continue; }
        if (player) {
            if ([record[@"world"] isEqualToString:@"*"]) { [text appendFormat:@"%@\n", record[@"message"]]; }
            else { [text appendFormat:@"<%@/%@> %@\n", record[@"player"], record[@"world"], record[@"message"]]; }
        } else { [text appendFormat:@"[console] %@\n", record[@"message"]]; }
    }
    if (text.length > 60000) {
        NSRange nextLine = [text rangeOfString:@"\n" options:0 range:NSMakeRange(text.length - 60000, 60000)];
        if (nextLine.location != NSNotFound) { [text deleteCharactersInRange:NSMakeRange(0, NSMaxRange(nextLine))]; }
    }
    self.output.text = text;
    if (text.length) { [self.output scrollRangeToVisible:NSMakeRange(text.length - 1, 1)]; }
}
- (void)refresh {
    if (self.fetching || !self.view.window) { return; }
    self.fetching = YES;
    AERequest(@"GET", @"/v1/console", self.offset ? @{@"offset": self.offset.stringValue} : nil, nil, nil,
        ^(NSData *body, NSHTTPURLResponse *response, NSError *error) {
            self.fetching = NO;
            NSString *failure = AEFailure(body, response, error);
            if (failure) { self.navigationItem.prompt = failure; return; }
            NSDictionary *payload = AEObject(body);
            if (![payload[@"records"] isKindOfClass:NSArray.class] || ![payload[@"offset"] isKindOfClass:NSNumber.class]) {
                self.navigationItem.prompt = @"Resposta de console inválida"; return;
            }
            if ([payload[@"reset"] boolValue]) { [self.records removeAllObjects]; }
            self.offset = payload[@"offset"];
            for (id record in payload[@"records"]) { if ([record isKindOfClass:NSDictionary.class]) { [self.records addObject:record]; } }
            if (self.records.count > 500) { [self.records removeObjectsInRange:NSMakeRange(0, self.records.count - 500)]; }
            self.navigationItem.prompt = @"Retorno do servidor; comandos têm acesso de console";
            [self render];
        });
}
- (void)submit {
    if (self.sending) { return; }
    NSString *text = self.input.text;
    if (!text.length) { return; }
    BOOL chat = self.mode.selectedSegmentIndex == 0;
    if ([text dataUsingEncoding:NSUTF8StringEncoding].length > (chat ? 251 : 255)) {
        AENotice(self, @"Limite de 251 bytes no chat ou 255 no comando."); return;
    }
    self.sending = YES; self.send.enabled = NO;
    AEJSON(chat ? @"/v1/chat" : @"/v1/console", @{(chat ? @"message" : @"line"): text},
        ^(NSData *body, NSHTTPURLResponse *response, NSError *error) {
            self.sending = NO; self.send.enabled = YES;
            NSString *failure = AEFailure(body, response, error);
            if (failure) { AENotice(self, failure); return; }
            if ([self.input.text isEqualToString:text]) { self.input.text = @""; }
            self.navigationItem.prompt = @"Enfileirado; aguarde o retorno do servidor";
            [self refresh];
        });
}
@end

static void AEPresent(UIViewController *presenter, UIViewController *root) {
    if (!presenter || presenter.isBeingDismissed) { return; }
    UINavigationController *navigation = [[UINavigationController alloc] initWithRootViewController:root];
    navigation.modalPresentationStyle = UIModalPresentationFullScreen;
    [presenter presentViewController:navigation animated:YES completion:nil];
}
void AEPresentFiles(UIViewController *presenter) { AEPresent(presenter, [[AEFiles alloc] initWithStyle:UITableViewStylePlain]); }
void AEPresentChat(UIViewController *presenter) { AEPresent(presenter, [AEChat new]); }
