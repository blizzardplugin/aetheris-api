#import <UIKit/UIKit.h>
#import <ReplayKit/ReplayKit.h>
#import <CoreImage/CoreImage.h>
#import <CoreMedia/CoreMedia.h>
#import <ImageIO/ImageIO.h>
#import <QuartzCore/QuartzCore.h>
#import <objc/runtime.h>
#import <dispatch/dispatch.h>
#include <atomic>
#include <algorithm>
#include <cmath>
#include <memory>
#include "AssistCore.hpp"
#include "SSAssistBridge.h"

// The native overlay reads ReplayKit frames and public UIKit touch events.
// It does not patch Dart code, write game state or forge purchases/results.
struct SSFrame {
    int width = 0, height = 0;
    double time = 0;
    std::vector<std::uint8_t> bytes;
    ss::Image image() const { return {bytes.data(), width, height, std::size_t(width)*4}; }
};

@interface SSCanvas : UIView
@property(nonatomic) ss::Result result;
@property(nonatomic) CGSize imageSize;
@property(nonatomic) BOOL showAim;
@property(nonatomic, copy) NSString *caption;
@property(nonatomic, copy) NSArray<NSValue *> *exclusions;
@end
@implementation SSCanvas
- (void)drawRect:(CGRect)rect {
    (void)rect;
    if(self.imageSize.width<=0 || self.imageSize.height<=0) return;
    CGContextRef c=UIGraphicsGetCurrentContext();
    if(!c) return;
    auto convert=[&](ss::Point p) { return CGPointMake(p.x*self.bounds.size.width/self.imageSize.width,
                                                     p.y*self.bounds.size.height/self.imageSize.height); };
    // ReplayKit includes our own overlay. Keep drawing outside the templates
    // and meter so it does not immediately invalidate the next video frame.
    for(NSValue *value in self.exclusions) {
        CGRect r=value.CGRectValue;
        r=CGRectMake(r.origin.x*self.bounds.size.width/self.imageSize.width,
                     r.origin.y*self.bounds.size.height/self.imageSize.height,
                     r.size.width*self.bounds.size.width/self.imageSize.width,
                     r.size.height*self.bounds.size.height/self.imageSize.height);
        CGContextBeginPath(c); CGContextAddRect(c,self.bounds); CGContextAddRect(c,r); CGContextEOClip(c);
    }
    const ss::Result &r=_result;
    UIColor *ink=[UIColor colorWithRed:1 green:.25 blue:.85 alpha:.95];
    CGContextSetStrokeColorWithColor(c,ink.CGColor);
    CGContextSetLineWidth(c,2);
    if(r.ballFound) {
        CGPoint p=convert(r.ball);
        CGContextStrokeEllipseInRect(c,CGRectMake(p.x-9,p.y-9,18,18));
        if(self.showAim) {
            CGFloat dashes[]={5,5}; CGContextSetLineDash(c,0,dashes,2);
            CGPoint target=convert(r.target);
            CGContextMoveToPoint(c,p.x,p.y); CGContextAddLineToPoint(c,target.x,target.y);
            CGContextStrokePath(c); CGContextSetLineDash(c,0,nullptr,0);
            CGContextStrokeEllipseInRect(c,CGRectMake(target.x-7,target.y-7,14,14));
        }
    }
    if(r.path.size()>1) {
        CGFloat dashes[]={3,4}; CGContextSetLineDash(c,0,dashes,2);
        CGPoint p=convert(r.path.front()); CGContextMoveToPoint(c,p.x,p.y);
        for(std::size_t i=1;i<r.path.size();++i) {
            p=convert(r.path[i]); CGContextAddLineToPoint(c,p.x,p.y);
        }
        CGContextStrokePath(c); CGContextSetLineDash(c,0,nullptr,0);
    }
    if(r.actorFound) {
        CGPoint p=convert(r.actor);
        CGContextStrokeRect(c,CGRectMake(p.x-13,p.y-13,26,26));
    }
    if(r.meter.found) {
        const auto &m=r.meter;
        CGRect box=CGRectMake(m.area.x*self.bounds.size.width/self.imageSize.width,
                             m.area.y*self.bounds.size.height/self.imageSize.height,
                             m.area.w*self.bounds.size.width/self.imageSize.width,
                             m.area.h*self.bounds.size.height/self.imageSize.height);
        CGContextSetLineWidth(c,m.inZone?4:1.5);
        CGContextStrokeRect(c,CGRectInset(box,-4,-4));
        NSString *text=m.inZone?@"AGORA":@"Timing acompanhado";
        [text drawAtPoint:CGPointMake(box.origin.x,MAX(8,box.origin.y-24))
          withAttributes:@{NSFontAttributeName:[UIFont boldSystemFontOfSize:16],
                           NSForegroundColorAttributeName:ink,
                           NSBackgroundColorAttributeName:[UIColor colorWithWhite:0 alpha:.8]}];
    }
    if(self.caption.length) {
        [self.caption drawAtPoint:CGPointMake(self.safeAreaInsets.left+80,self.safeAreaInsets.top+5)
                  withAttributes:@{NSFontAttributeName:[UIFont systemFontOfSize:11],
                    NSForegroundColorAttributeName:UIColor.whiteColor,
                    NSBackgroundColorAttributeName:[UIColor colorWithWhite:0 alpha:.8]}];
    }
}
@end

@interface SSWindow : UIWindow
@property(nonatomic, weak) SSCanvas *canvas;
@end
@implementation SSWindow
- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event {
    UIView *hit=[super hitTest:point withEvent:event];
    if(hit==self.rootViewController.view || hit==self.canvas) return nil;
    return hit;
}
@end

@interface SSRoot : UIViewController
@property(nonatomic, copy) void (^onLayout)(void);
@end
@implementation SSRoot
- (void)viewDidLayoutSubviews { [super viewDidLayoutSubviews]; if(self.onLayout) self.onLayout(); }
- (BOOL)prefersStatusBarHidden { return YES; }
@end

@interface SSCalibrationView : UIView
@property(nonatomic, strong) UIImageView *image;
@property(nonatomic, strong) UILabel *prompt;
@property(nonatomic, strong) CAShapeLayer *selection;
@property(nonatomic) CGPoint origin;
@property(nonatomic, copy) void (^selected)(CGRect);
@property(nonatomic, copy) void (^cancelled)(void);
@end
@implementation SSCalibrationView
- (instancetype)initWithFrame:(CGRect)frame {
    if((self=[super initWithFrame:frame])) {
        self.backgroundColor=UIColor.blackColor;
        _image=[[UIImageView alloc] initWithFrame:self.bounds];
        _image.autoresizingMask=UIViewAutoresizingFlexibleWidth|UIViewAutoresizingFlexibleHeight;
        [self addSubview:_image];
        _selection=[CAShapeLayer layer]; _selection.strokeColor=UIColor.magentaColor.CGColor;
        _selection.fillColor=UIColor.clearColor.CGColor; _selection.lineWidth=2;
        [self.layer addSublayer:_selection];
        _prompt=[[UILabel alloc] initWithFrame:CGRectZero]; _prompt.numberOfLines=4;
        _prompt.font=[UIFont boldSystemFontOfSize:14]; _prompt.textColor=UIColor.whiteColor;
        _prompt.backgroundColor=[UIColor colorWithWhite:0 alpha:.85]; [self addSubview:_prompt];
        UIButton *cancel=[UIButton buttonWithType:UIButtonTypeSystem];
        cancel.tag=77; [cancel setTitle:@"Cancelar" forState:UIControlStateNormal];
        cancel.backgroundColor=[UIColor colorWithWhite:.15 alpha:1]; cancel.tintColor=UIColor.whiteColor;
        [cancel addTarget:self action:@selector(cancel) forControlEvents:UIControlEventTouchUpInside];
        [self addSubview:cancel];
        UIButton *instructions=[UIButton buttonWithType:UIButtonTypeSystem]; instructions.tag=78;
        [instructions setTitle:@"Ocultar texto" forState:UIControlStateNormal];
        instructions.tintColor=UIColor.whiteColor; instructions.backgroundColor=[UIColor colorWithWhite:.15 alpha:1];
        [instructions addTarget:self action:@selector(toggleInstructions:) forControlEvents:UIControlEventTouchUpInside];
        [self addSubview:instructions];
        UIPanGestureRecognizer *pan=[[UIPanGestureRecognizer alloc] initWithTarget:self action:@selector(pan:)];
        pan.maximumNumberOfTouches=1; [self addGestureRecognizer:pan];
    } return self;
}
- (void)layoutSubviews {
    [super layoutSubviews]; UIEdgeInsets insets=self.safeAreaInsets;
    self.prompt.frame=CGRectMake(insets.left+8,insets.top+8,MAX(100,self.bounds.size.width-insets.left-insets.right-120),80);
    [self viewWithTag:77].frame=CGRectMake(self.bounds.size.width-insets.right-104,insets.top+8,96,40);
    [self viewWithTag:78].frame=CGRectMake(self.bounds.size.width-insets.right-104,insets.top+52,96,32);
}
- (void)cancel { if(self.cancelled) self.cancelled(); }
- (void)toggleInstructions:(UIButton *)button {
    self.prompt.hidden=!self.prompt.hidden;
    [button setTitle:self.prompt.hidden?@"Mostrar texto":@"Ocultar texto" forState:UIControlStateNormal];
}
- (void)pan:(UIPanGestureRecognizer *)pan {
    CGPoint p=[pan locationInView:self];
    if(pan.state==UIGestureRecognizerStateBegan) self.origin=p;
    CGRect r=CGRectMake(MIN(self.origin.x,p.x),MIN(self.origin.y,p.y),fabs(p.x-self.origin.x),fabs(p.y-self.origin.y));
    self.selection.path=[UIBezierPath bezierPathWithRect:r].CGPath;
    if(pan.state==UIGestureRecognizerStateEnded && self.selected) self.selected(r);
}
@end

@interface SSClient : NSObject <RPScreenRecorderDelegate> {
    dispatch_queue_t _queue;
    CIContext *_context;
    CGColorSpaceRef _colorSpace;
    std::atomic<bool> _busy;
    std::atomic<bool> _active;
    std::atomic<bool> _suspended;
    std::atomic<bool> _aiming;
    std::atomic<double> _dragX,_dragY,_viewWidth,_viewHeight;
    std::atomic<unsigned> _generation;
    std::atomic<double> _lastAccepted;
    ss::Engine _engine;
    ss::Settings _settings;
    ss::Calibration _calibration,_draft;
    ss::Result _result;
    std::shared_ptr<SSFrame> _latest,_frozen;
    __weak UITouch *_trackedTouch;
    ss::Point _dragStart;
    SSAssistTimingAction _action;
    void *_actionContext;
    BOOL _autoTiming,_starting,_stopping,_ownsCapture,_cancelStart;
    NSArray<NSNumber *> *_steps;
    NSUInteger _step;
    double _calibrationRequested;
    NSTimer *_refresh;
}
@property(nonatomic, strong) SSWindow *window;
@property(nonatomic, weak) UIWindow *host;
@property(nonatomic, strong) SSCanvas *canvas;
@property(nonatomic, strong) UIButton *toggle;
@property(nonatomic, strong) UIScrollView *panel;
@property(nonatomic, strong) UIStackView *stack;
@property(nonatomic, strong) UILabel *status;
@property(nonatomic, strong) UILabel *modelLabel;
@property(nonatomic, strong) UIButton *captureButton;
@property(nonatomic, strong) UIButton *autoButton;
@property(nonatomic, strong) SSCalibrationView *wizard;
@property(nonatomic, strong) UIImpactFeedbackGenerator *feedback;
@property(nonatomic, copy) NSString *message;
+ (instancetype)shared;
- (void)attach;
- (void)observe:(UIEvent *)event;
- (void)registerAction:(SSAssistTimingAction)action context:(void *)context;
- (BOOL)consume:(CMSampleBufferRef)sample timestamp:(double)time epoch:(unsigned)epoch;
@end

static NSString *const SSPrefs=@"StrikerAssist.Parameters.v1";
static NSArray<NSString *> *SSModes(void) { return @[@"Chute",@"Falta",@"Passe",@"Escanteio",@"Cabeceio"]; }
static BOOL SSAllowedHost(void) {
    NSBundle *b=NSBundle.mainBundle;
    if([b.bundleIdentifier isEqualToString:@"com.kagan.strikersaga"]) return YES;
    return [[b objectForInfoDictionaryKey:@"CFBundleName"] isEqualToString:@"Striker Saga"] &&
           [[b objectForInfoDictionaryKey:@"CFBundleExecutable"] isEqualToString:@"Runner"];
}
static UIImage *SSImage(const std::shared_ptr<SSFrame> &f) {
    if(!f || f->bytes.empty()) return nil;
    CFDataRef data=CFDataCreate(kCFAllocatorDefault,f->bytes.data(),(CFIndex)f->bytes.size());
    if(!data) return nil;
    CGDataProviderRef provider=CGDataProviderCreateWithCFData(data);
    CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image=CGImageCreate(f->width,f->height,8,32,f->width*4,space,
        kCGBitmapByteOrder32Big|kCGImageAlphaPremultipliedLast,provider,nullptr,false,kCGRenderingIntentDefault);
    UIImage *ui=image?[UIImage imageWithCGImage:image]:nil;
    if(image) CGImageRelease(image);
    CGColorSpaceRelease(space); CGDataProviderRelease(provider); CFRelease(data);
    return ui;
}

@implementation SSClient
+ (instancetype)shared {
    static SSClient *client; static dispatch_once_t once;
    dispatch_once(&once,^{ client=[SSClient new]; }); return client;
}
- (instancetype)init {
    if((self=[super init])) {
        _queue=dispatch_queue_create("br.aetheris.striker-assist.frames",DISPATCH_QUEUE_SERIAL);
        _busy.store(false); _active.store(false); _aiming.store(false);
        _dragX.store(0); _dragY.store(0); _viewWidth.store(0); _viewHeight.store(0);
        _lastAccepted.store(0); _generation.store(1); _suspended.store(true);
        self.message=@"Inicie a captura e calibre no modo de treino.";
        NSDictionary *p=[NSUserDefaults.standardUserDefaults dictionaryForKey:SSPrefs];
        if(p) {
            NSInteger mode=[p[@"mode"] integerValue];
            _settings.mode=static_cast<ss::Mode>(std::clamp<NSInteger>(mode,0,4));
            auto read=[&](NSString *key,double fallback,double lo,double hi) {
                NSNumber *n=p[key]; double v=[n isKindOfClass:NSNumber.class]?n.doubleValue:fallback;
                return std::isfinite(v)?std::clamp(v,lo,hi):fallback;
            };
            _settings.drag=read(@"drag",.8,0,4); _settings.curve=read(@"curve",0,-3,3);
            _settings.dragToSpeed=read(@"gain",5,.5,12); _settings.latency=read(@"latency",.035,0,.15);
            _settings.verticalMeter=[p[@"vertical"] boolValue];
        }
        self.feedback=[[UIImpactFeedbackGenerator alloc] initWithStyle:UIImpactFeedbackStyleLight];
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(background:)
            name:UIApplicationDidEnterBackgroundNotification object:nil];
        [NSNotificationCenter.defaultCenter addObserver:self selector:@selector(foreground:)
            name:UIApplicationDidBecomeActiveNotification object:nil];
    } return self;
}
- (void)dealloc { if(_colorSpace) CGColorSpaceRelease(_colorSpace); }
- (UIButton *)button:(NSString *)title action:(SEL)action {
    UIButton *button=[UIButton buttonWithType:UIButtonTypeSystem];
    [button setTitle:title forState:UIControlStateNormal]; button.tintColor=UIColor.whiteColor;
    button.titleLabel.font=[UIFont systemFontOfSize:13];
    button.backgroundColor=[UIColor colorWithWhite:.19 alpha:1]; button.layer.cornerRadius=7;
    [button.heightAnchor constraintGreaterThanOrEqualToConstant:36].active=YES;
    [button addTarget:self action:action forControlEvents:UIControlEventTouchUpInside];
    [self.stack addArrangedSubview:button]; return button;
}
- (void)addSwitch:(NSString *)title tag:(NSInteger)tag on:(BOOL)on {
    UIStackView *row=[UIStackView new]; row.axis=UILayoutConstraintAxisHorizontal;
    UILabel *label=[UILabel new]; label.text=title; label.textColor=UIColor.whiteColor;
    label.font=[UIFont systemFontOfSize:13]; [row addArrangedSubview:label];
    UISwitch *control=[UISwitch new]; control.tag=tag; control.on=on;
    [control addTarget:self action:@selector(settingSwitch:) forControlEvents:UIControlEventValueChanged];
    [row addArrangedSubview:control]; [self.stack addArrangedSubview:row];
}
- (void)addSlider:(NSString *)title tag:(NSInteger)tag value:(double)value min:(double)lo max:(double)hi {
    UILabel *label=[UILabel new]; label.text=title; label.textColor=UIColor.whiteColor;
    label.font=[UIFont systemFontOfSize:12]; [self.stack addArrangedSubview:label];
    UISlider *slider=[UISlider new]; slider.tag=tag; slider.minimumValue=lo; slider.maximumValue=hi; slider.value=value;
    [slider addTarget:self action:@selector(settingSlider:) forControlEvents:UIControlEventValueChanged];
    [self.stack addArrangedSubview:slider];
}
- (void)attach {
    NSAssert(NSThread.isMainThread,@"UIKit requires main queue");
    if(self.window || !SSAllowedHost()) return;
    UIWindow *host=nil;
    for(UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if(![scene isKindOfClass:UIWindowScene.class] || scene.activationState!=UISceneActivationStateForegroundActive) continue;
        for(UIWindow *w in ((UIWindowScene *)scene).windows) {
            if(!w.hidden && w.rootViewController && w.windowLevel==UIWindowLevelNormal) {
                if(w.isKeyWindow) { host=w; break; }
                if(!host) host=w;
            }
        }
        if(host) break;
    }
    if(!host) {
        __weak SSClient *weak=self;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,NSEC_PER_SEC),dispatch_get_main_queue(),^{ [weak attach]; });
        return;
    }
    self.host=host;
    self.window=[[SSWindow alloc] initWithWindowScene:host.windowScene];
    self.window.frame=host.windowScene.coordinateSpace.bounds;
    self.window.backgroundColor=UIColor.clearColor; self.window.windowLevel=UIWindowLevelNormal+100;
    SSRoot *root=[SSRoot new]; root.view.backgroundColor=UIColor.clearColor;
    self.window.rootViewController=root;
    self.canvas=[[SSCanvas alloc] initWithFrame:root.view.bounds]; self.canvas.backgroundColor=UIColor.clearColor;
    self.canvas.userInteractionEnabled=NO;
    self.canvas.autoresizingMask=UIViewAutoresizingFlexibleWidth|UIViewAutoresizingFlexibleHeight;
    [root.view addSubview:self.canvas]; self.window.canvas=self.canvas;
    self.toggle=[UIButton buttonWithType:UIButtonTypeSystem]; self.toggle.tintColor=UIColor.whiteColor;
    self.toggle.backgroundColor=[UIColor colorWithRed:.45 green:.05 blue:.4 alpha:.95];
    self.toggle.layer.cornerRadius=18; [self.toggle setTitle:@"SS" forState:UIControlStateNormal];
    self.toggle.accessibilityLabel=@"Abrir Striker Assist";
    [self.toggle addTarget:self action:@selector(togglePanel) forControlEvents:UIControlEventTouchUpInside];
    [root.view addSubview:self.toggle];
    self.panel=[UIScrollView new]; self.panel.backgroundColor=[UIColor colorWithWhite:.06 alpha:.98];
    self.panel.layer.cornerRadius=12; self.panel.hidden=YES; [root.view addSubview:self.panel];
    self.stack=[UIStackView new]; self.stack.axis=UILayoutConstraintAxisVertical; self.stack.spacing=9;
    self.stack.translatesAutoresizingMaskIntoConstraints=NO; [self.panel addSubview:self.stack];
    [NSLayoutConstraint activateConstraints:@[
        [self.stack.leadingAnchor constraintEqualToAnchor:self.panel.contentLayoutGuide.leadingAnchor constant:12],
        [self.stack.trailingAnchor constraintEqualToAnchor:self.panel.contentLayoutGuide.trailingAnchor constant:-12],
        [self.stack.topAnchor constraintEqualToAnchor:self.panel.contentLayoutGuide.topAnchor constant:12],
        [self.stack.bottomAnchor constraintEqualToAnchor:self.panel.contentLayoutGuide.bottomAnchor constant:-12],
        [self.stack.widthAnchor constraintEqualToAnchor:self.panel.frameLayoutGuide.widthAnchor constant:-24]]];
    self.status=[UILabel new]; self.status.numberOfLines=0; self.status.textColor=UIColor.whiteColor;
    self.status.font=[UIFont systemFontOfSize:12]; [self.stack addArrangedSubview:self.status];
    UISegmentedControl *modes=[[UISegmentedControl alloc] initWithItems:SSModes()];
    modes.selectedSegmentIndex=(NSInteger)_settings.mode;
    [modes addTarget:self action:@selector(modeChanged:) forControlEvents:UIControlEventValueChanged];
    [self.stack addArrangedSubview:modes];
    self.captureButton=[self button:@"Iniciar captura ReplayKit" action:@selector(toggleCapture)];
    [self button:@"Calibrar mira: bola, 2 referências e alvo" action:@selector(calibrateAim)];
    [self button:@"Calibrar timing: barra e ponteiro" action:@selector(calibrateTiming)];
    [self button:@"Marcar goleiro / receptor do passe" action:@selector(calibrateActor)];
    [self addSwitch:@"Mira e alvo sugerido" tag:1 on:_settings.aim];
    [self addSwitch:@"Trajetória 2D estimada" tag:2 on:_settings.trajectory];
    [self addSwitch:@"Alerta de timing e vibração" tag:3 on:_settings.timing];
    [self addSwitch:@"Acompanhar goleiro / receptor" tag:4 on:_settings.actor];
    [self addSwitch:@"Medidor vertical" tag:5 on:_settings.verticalMeter];
    self.modelLabel=[UILabel new]; self.modelLabel.numberOfLines=0; self.modelLabel.textColor=UIColor.lightGrayColor;
    self.modelLabel.font=[UIFont systemFontOfSize:11]; [self.stack addArrangedSubview:self.modelLabel];
    [self addSlider:@"Arrasto → velocidade (ganho manual)" tag:1 value:_settings.dragToSpeed min:.5 max:12];
    [self addSlider:@"Desaceleração estimada" tag:2 value:_settings.drag min:0 max:4];
    [self addSlider:@"Curva estimada: esquerda ↔ direita" tag:3 value:_settings.curve min:-3 max:3];
    [self addSlider:@"Antecipação do alerta: 0–150 ms" tag:4 value:_settings.latency*1000 min:0 max:150];
    self.autoButton=[self button:@"Auto timing: adaptador indisponível" action:@selector(toggleAutomatic)];
    self.autoButton.enabled=_action!=nullptr;
    if(_action) [self.autoButton setTitle:@"Auto timing: desligado (adaptador externo)" forState:UIControlStateNormal];
    [self button:@"Limpar calibração e desligar" action:@selector(resetAll)];
    [self button:@"Fechar painel" action:@selector(togglePanel)];
    __weak SSClient *weak=self;
    root.onLayout=^{ [weak layout]; };
    [self layout]; self.window.hidden=NO;
    _refresh=[NSTimer scheduledTimerWithTimeInterval:.1 repeats:YES block:^(NSTimer *timer) { (void)timer; [weak refresh]; }];
    [self refresh];
}
- (void)layout {
    CGRect bounds=self.window.rootViewController.view.bounds;
    UIEdgeInsets insets=self.window.rootViewController.view.safeAreaInsets;
    _viewWidth.store(bounds.size.width); _viewHeight.store(bounds.size.height);
    self.toggle.frame=CGRectMake(insets.left+10,insets.top+14,48,38);
    CGFloat width=MIN(380,bounds.size.width-insets.left-insets.right-16);
    self.panel.frame=CGRectMake(insets.left+8,insets.top+58,width,MAX(80,bounds.size.height-insets.top-insets.bottom-66));
    if(self.wizard && !CGSizeEqualToSize(self.wizard.bounds.size,bounds.size)) {
        [self cancelCalibration]; self.message=@"A orientação mudou. Refaça a calibração.";
    }
}
- (void)togglePanel {
    self.panel.hidden=!self.panel.hidden;
    _suspended.store(!self.panel.hidden || self.wizard!=nil);
    _aiming.store(false); _trackedTouch=nil;
    if(!self.panel.hidden) { self.canvas.result={}; [self.canvas setNeedsDisplay]; }
    [self refresh];
}
- (void)saveParameters {
    [NSUserDefaults.standardUserDefaults setObject:@{@"mode":@((int)_settings.mode),@"drag":@(_settings.drag),
        @"curve":@(_settings.curve),@"gain":@(_settings.dragToSpeed),@"latency":@(_settings.latency),
        @"vertical":@(_settings.verticalMeter)} forKey:SSPrefs];
}
- (void)applyConfiguration {
    _generation.fetch_add(1); _aiming.store(false); _trackedTouch=nil; _result={};
    ss::Calibration calibration=_calibration; ss::Settings settings=_settings;
    dispatch_async(_queue,^{ self->_engine.configure(calibration,settings); });
    [self saveParameters]; [self refresh];
}
- (void)settingSwitch:(UISwitch *)control {
    switch(control.tag) {
        case 1:_settings.aim=control.on;break; case 2:_settings.trajectory=control.on;break;
        case 3:_settings.timing=control.on;break; case 4:_settings.actor=control.on;break;
        case 5:_settings.verticalMeter=control.on;break; default:return;
    } [self applyConfiguration];
}
- (void)settingSlider:(UISlider *)slider {
    switch(slider.tag) {
        case 1:_settings.dragToSpeed=slider.value;break; case 2:_settings.drag=slider.value;break;
        case 3:_settings.curve=slider.value;break; case 4:_settings.latency=slider.value/1000.;break;
        default:return;
    } [self applyConfiguration];
}
- (void)modeChanged:(UISegmentedControl *)control {
    _settings.mode=static_cast<ss::Mode>(control.selectedSegmentIndex);
    _calibration={}; _autoTiming=NO;
    self.message=@"Modo alterado: calibre os alvos e controles desta tela.";
    [self applyConfiguration];
}
- (void)toggleCapture {
    if(_active.load() || _starting) { [self stopCapture]; return; }
    if(_stopping) { self.message=@"Aguarde a captura anterior encerrar."; [self refresh]; return; }
    RPScreenRecorder *recorder=RPScreenRecorder.sharedRecorder;
    if(!recorder.available || recorder.recording) {
        self.message=@"ReplayKit indisponível ou outra gravação está ativa."; [self refresh]; return;
    }
    _starting=YES; _cancelStart=NO; _ownsCapture=YES; _lastAccepted.store(0);
    recorder.microphoneEnabled=NO; recorder.delegate=self;
    self.message=@"Aguardando autorização do ReplayKit…"; [self refresh];
    __weak SSClient *weak=self;
    [recorder startCaptureWithHandler:^(CMSampleBufferRef sample,RPSampleBufferType type,NSError *error) {
        SSClient *strong=weak; if(!strong) return;
        if(error) {
            dispatch_async(dispatch_get_main_queue(),^{ strong.message=error.localizedDescription; [strong stopCapture]; });
            return;
        }
        if(type!=RPSampleBufferTypeVideo || !strong->_active.load()) return;
        double now=CACurrentMediaTime();
        if(now-strong->_lastAccepted.load()<1./15 || strong->_busy.exchange(true)) return;
        strong->_lastAccepted.store(now);
        unsigned epoch=strong->_generation.load(); CFRetain(sample);
        dispatch_async(strong->_queue,^{
            BOOL pending=NO;
            @autoreleasepool { pending=[strong consume:sample timestamp:now epoch:epoch]; }
            CFRelease(sample);
            if(!pending) strong->_busy.store(false);
        });
    } completionHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(),^{
            SSClient *strong=weak; if(!strong) return;
            BOOL cancelled=strong->_cancelStart; strong->_starting=NO; strong->_cancelStart=NO;
            if(error) {
                strong->_ownsCapture=NO; strong->_active.store(false);
                strong.message=error.localizedDescription;
            } else if(cancelled) {
                [strong stopCapture];
            } else {
                strong->_active.store(true);
                strong.message=@"Captura ativa. Calibre; depois feche o painel para analisar.";
            }
            [strong refresh];
        });
    }];
}
- (void)stopCapture {
    _active.store(false); _generation.fetch_add(1); _aiming.store(false); _trackedTouch=nil;
    _latest.reset(); _result={}; [self cancelCalibration];
    if(_starting) { _cancelStart=YES; self.message=@"Cancelando início da captura…"; [self refresh]; return; }
    if(!_ownsCapture || _stopping) { [self refresh]; return; }
    _stopping=YES;
    [RPScreenRecorder.sharedRecorder stopCaptureWithHandler:^(NSError *error) {
        dispatch_async(dispatch_get_main_queue(),^{
            self->_stopping=NO; self->_ownsCapture=NO;
            self.message=error?error.localizedDescription:@"Captura encerrada.";
            [self refresh];
        });
    }];
}
- (void)background:(NSNotification *)note { (void)note; if(_active.load()||_starting) [self stopCapture]; }
- (void)foreground:(NSNotification *)note { (void)note; [self attach]; }
- (void)screenRecorder:(RPScreenRecorder *)screenRecorder didStopRecordingWithError:(NSError *)error
    previewViewController:(RPPreviewViewController *)previewViewController {
    (void)screenRecorder; (void)previewViewController;
    dispatch_async(dispatch_get_main_queue(),^{
        self->_active.store(false); self->_ownsCapture=NO; self->_starting=NO; self->_stopping=NO;
        self->_generation.fetch_add(1); self->_latest.reset(); self->_result={};
        [self cancelCalibration]; self.message=error.localizedDescription?:@"ReplayKit encerrou a captura.";
        [self refresh];
    });
}
- (BOOL)consume:(CMSampleBufferRef)sample timestamp:(double)time epoch:(unsigned)epoch {
    if(!_active.load() || epoch!=_generation.load()) return NO;
    CVPixelBufferRef buffer=CMSampleBufferGetImageBuffer(sample); if(!buffer) return NO;
    // GPU resources are created only after an explicit successful capture,
    // never while the host Flutter engine is booting.
    if(!_context) _context=[CIContext contextWithOptions:@{kCIContextCacheIntermediates:@NO}];
    if(!_colorSpace) _colorSpace=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    if(!_context || !_colorSpace) return NO;
    CIImage *image=[CIImage imageWithCVPixelBuffer:buffer];
    CFTypeRef orientation=CMGetAttachment(sample,(__bridge CFStringRef)RPVideoSampleOrientationKey,nullptr);
    if(orientation && CFGetTypeID(orientation)==CFNumberGetTypeID()) {
        int value=1; CFNumberGetValue((CFNumberRef)orientation,kCFNumberIntType,&value);
        if(value>=1 && value<=8) image=[image imageByApplyingCGOrientation:(CGImagePropertyOrientation)value];
    }
    CGRect extent=image.extent;
    double vw=_viewWidth.load(),vh=_viewHeight.load();
    if(vw<=0 || vh<=0 || CGRectIsEmpty(extent) || CGRectIsInfinite(extent)) return NO;
    if(fabs(extent.size.width/extent.size.height-vw/vh)>.08) return NO;
    double scale=std::min(1.,640./std::max(extent.size.width,extent.size.height));
    image=[image imageByApplyingTransform:CGAffineTransformMakeTranslation(-extent.origin.x,-extent.origin.y)];
    image=[image imageByApplyingTransform:CGAffineTransformMakeScale(scale,scale)];
    auto frame=std::make_shared<SSFrame>();
    frame->width=int(extent.size.width*scale); frame->height=int(extent.size.height*scale); frame->time=time;
    if(frame->width<8 || frame->height<8) return NO;
    frame->bytes.resize(std::size_t(frame->width)*frame->height*4);
    [_context render:image toBitmap:frame->bytes.data() rowBytes:frame->width*4
        bounds:CGRectMake(0,0,frame->width,frame->height) format:kCIFormatRGBA8 colorSpace:_colorSpace];
    ss::Result result;
    if(!_suspended.load()) result=_engine.analyze(frame->image(),time,_aiming.load(),{_dragX.load(),_dragY.load()});
    dispatch_async(dispatch_get_main_queue(),^{
        self->_busy.store(false); // At most one frame can wait for the main queue.
        if(!self->_active.load() || epoch!=self->_generation.load()) return;
        self->_latest=frame;
        if(self->_steps && !self.wizard && frame->time>=self->_calibrationRequested+.25) {
            [self beginCalibration:frame]; return;
        }
        if(self->_suspended.load() || CACurrentMediaTime()-time>.2) return;
        self->_result=result;
        if(result.meter.pulse) {
            [self.feedback impactOccurred];
            if(self->_autoTiming && self->_action) self->_action(self->_actionContext);
        }
        [self refresh];
    });
    return YES;
}
- (void)requestCalibration:(NSArray<NSNumber *> *)steps {
    if(!_active.load()) { self.message=@"Inicie a captura primeiro."; [self refresh]; return; }
    if(self.wizard) [self cancelCalibration];
    _steps=steps; _step=0; _calibrationRequested=CACurrentMediaTime();
    self.panel.hidden=YES; _suspended.store(true); _aiming.store(false);
    self.canvas.result={}; [self.canvas setNeedsDisplay];
    self.message=@"Aguardando um quadro sem o painel…";
    unsigned epoch=_generation.load();
    __weak SSClient *weak=self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,3*NSEC_PER_SEC),dispatch_get_main_queue(),^{
        SSClient *strong=weak;
        if(strong && strong->_steps && !strong.wizard && epoch==strong->_generation.load()) {
            [strong cancelCalibration]; strong.panel.hidden=NO; strong->_suspended.store(true);
            strong.message=@"Nenhum quadro recebido. Verifique ReplayKit e a orientação."; [strong refresh];
        }
    });
}
- (void)calibrateAim { [self requestCalibration:@[@0,@1,@2,@3]]; }
- (void)calibrateTiming { [self requestCalibration:@[@4,@5]]; }
- (void)calibrateActor { [self requestCalibration:@[@6]]; }
- (void)beginCalibration:(const std::shared_ptr<SSFrame> &)frame {
    _frozen=frame; _draft=_calibration;
    if(_draft.width!=frame->width || _draft.height!=frame->height) _draft={};
    _draft.width=frame->width; _draft.height=frame->height;
    self.wizard=[[SSCalibrationView alloc] initWithFrame:self.window.rootViewController.view.bounds];
    self.wizard.image.image=SSImage(frame);
    self.wizard.autoresizingMask=UIViewAutoresizingFlexibleWidth|UIViewAutoresizingFlexibleHeight;
    __weak SSClient *weak=self;
    self.wizard.cancelled=^{ [weak cancelCalibration]; };
    self.wizard.selected=^(CGRect selection) { [weak calibrationSelection:selection]; };
    [self.window.rootViewController.view addSubview:self.wizard]; [self calibrationPrompt];
}
- (void)calibrationPrompt {
    NSArray<NSString *> *prompts=@[
        @"BOLA: arraste uma caixa justa em torno da bola. Inclua uma pequena borda de fundo.",
        @"REFERÊNCIA 1: marque um detalhe fixo e contrastante do cenário, como a trave esquerda.",
        @"REFERÊNCIA 2: marque outro detalhe fixo, distante do primeiro, como a trave direita.",
        @"ALVO: marque a área do gol; para passes, a região onde o receptor pode receber.",
        @"BARRA: marque só o medidor de timing, incluindo a zona verde e o percurso do ponteiro.",
        @"PONTEIRO: marque uma caixa pequena em torno do ponteiro, dentro da barra anterior.",
        @"ATOR: marque o goleiro; em passe/escanteio, marque o receptor. Ele precisa ser distinguível."
    ];
    NSUInteger stage=_steps[_step].unsignedIntegerValue;
    self.wizard.prompt.text=[NSString stringWithFormat:@"%lu/%lu — %@",
        (unsigned long)_step+1,(unsigned long)_steps.count,prompts[stage]];
    self.wizard.selection.path=nullptr;
}
- (void)calibrationSelection:(CGRect)selection {
    if(!_frozen || !_steps || _step>=_steps.count) return;
    CGSize bounds=self.wizard.bounds.size;
    if(bounds.width<=0 || bounds.height<=0) return;
    ss::Rect r{selection.origin.x*_frozen->width/bounds.width,selection.origin.y*_frozen->height/bounds.height,
        selection.size.width*_frozen->width/bounds.width,selection.size.height*_frozen->height/bounds.height};
    if(!r.valid() || r.x<0 || r.y<0 || r.x+r.w>_frozen->width || r.y+r.h>_frozen->height) return;
    NSUInteger stage=_steps[_step].unsignedIntegerValue;
    if(stage==3) _draft.target=r;
    else if(stage==4) _draft.meter=r;
    else {
        auto patch=ss::capturePatch(_frozen->image(),r);
        if(!patch.ready) {
            self.wizard.prompt.text=@"Seleção sem contraste ou grande demais. Marque um detalhe menor, com bordas visíveis."; return;
        }
        switch(stage) {
            case 0:_draft.ball=patch;break; case 1:_draft.left=patch;break; case 2:_draft.right=patch;break;
            case 5:
                if(r.x<_draft.meter.x || r.y<_draft.meter.y || r.x+r.w>_draft.meter.x+_draft.meter.w || r.y+r.h>_draft.meter.y+_draft.meter.h) {
                    self.wizard.prompt.text=@"Marque o ponteiro inteiramente dentro da barra."; return;
                }
                _draft.cursor=patch;break;
            case 6:_draft.actor=patch;break; default:return;
        }
    }
    ++_step;
    if(_step<_steps.count) { [self calibrationPrompt]; return; }
    if(_draft.aimReady() && ss::length(_draft.left.original-_draft.right.original)<20) {
        self.wizard.prompt.text=@"Referências próximas demais. Cancele e marque detalhes mais distantes."; --_step; return;
    }
    _calibration=_draft; [self cancelCalibration]; self.message=@"Calibrado. As linhas são estimativas 2D manuais.";
    [self applyConfiguration];
}
- (void)cancelCalibration {
    [self.wizard removeFromSuperview]; self.wizard=nil;
    _frozen.reset(); _steps=nil; _suspended.store(!self.panel.hidden); _aiming.store(false);
}
- (void)registerAction:(SSAssistTimingAction)action context:(void *)context {
    _action=action; _actionContext=context; _autoTiming=NO;
    self.autoButton.enabled=action!=nullptr;
    [self.autoButton setTitle:action?@"Auto timing: desligado (adaptador externo)":@"Auto timing: adaptador indisponível"
        forState:UIControlStateNormal];
}
- (void)toggleAutomatic {
    if(!_action) return;
    _autoTiming=!_autoTiming;
    [self.autoButton setTitle:_autoTiming?@"Auto timing: ligado (adaptador externo)":@"Auto timing: desligado (adaptador externo)"
        forState:UIControlStateNormal];
}
- (void)resetAll {
    _calibration={}; _autoTiming=NO; [self stopCapture]; [self applyConfiguration];
    self.message=@"Calibração apagada; captura encerrada."; [self refresh];
}
- (void)observe:(UIEvent *)event {
    for(UITouch *touch in event.allTouches) {
        if(touch==_trackedTouch && (touch.phase==UITouchPhaseEnded || touch.phase==UITouchPhaseCancelled)) {
            _aiming.store(false); _trackedTouch=nil;
        }
    }
    if(!_active.load() || _suspended.load() || !_result.ballFound || CACurrentMediaTime()-_result.timestamp>.2) return;
    NSSet<UITouch *> *touches=event.allTouches;
    if(touches.count!=1) { _aiming.store(false); _trackedTouch=nil; return; }
    UITouch *touch=touches.anyObject;
    if(touch.window==self.window) return;
    CGPoint point=[touch locationInView:self.window.rootViewController.view];
    CGSize size=self.window.rootViewController.view.bounds.size;
    if(size.width<=0 || size.height<=0 || !_latest) return;
    ss::Point image{point.x*_latest->width/size.width,point.y*_latest->height/size.height};
    if(touch.phase==UITouchPhaseBegan) {
        CGPoint ball=CGPointMake(_result.ball.x*size.width/_latest->width,_result.ball.y*size.height/_latest->height);
        if(std::hypot(ball.x-point.x,ball.y-point.y)>32) return;
        _trackedTouch=touch; _dragStart=_result.camera.inverse(image);
        _dragX.store(0); _dragY.store(0); _aiming.store(true);
    }
    if(touch!=_trackedTouch) return;
    if(touch.phase==UITouchPhaseEnded || touch.phase==UITouchPhaseCancelled) {
        _aiming.store(false); _trackedTouch=nil; return;
    }
    ss::Point delta=_result.camera.inverse(image)-_dragStart;
    _dragX.store(delta.x); _dragY.store(delta.y);
}
- (void)refresh {
    if(!self.window) return;
    NSString *mode=SSModes()[(NSUInteger)_settings.mode];
    NSString *tracking=@"Sem calibração de mira";
    switch(_result.state) {
        case ss::State::Tracking:tracking=@"Bola acompanhada";break;
        case ss::State::ReferencesLost:tracking=@"Referências perdidas — recalibre";break;
        case ss::State::BallLost:tracking=@"Bola não reconhecida";break;
        case ss::State::SizeChanged:tracking=@"Tamanho mudou — recalibre";break;
        default:break;
    }
    if(_calibration.timingReady()) tracking=[tracking stringByAppendingString:_result.meter.found?@" · Medidor acompanhado":@" · Medidor não reconhecido"];
    self.status.text=[NSString stringWithFormat:@"Striker Assist 0.1 · %@\n%@\n%@\nAutochute sem adaptador. Isolamento do ranking não validado.",mode,self.message,tracking];
    self.modelLabel.text=[NSString stringWithFormat:@"Modelo 2D manual: ganho %.1f · desaceleração %.2f · curva %.2f · antecipação %.0f ms. Altura e física real não recuperadas.",
        _settings.dragToSpeed,_settings.drag,_settings.curve,_settings.latency*1000];
    [self.captureButton setTitle:(_active.load()||_starting)?@"Parar captura":@"Iniciar captura ReplayKit" forState:UIControlStateNormal];
    BOOL fresh=_active.load() && !_suspended.load() && _result.timestamp>0 && CACurrentMediaTime()-_result.timestamp<.25;
    if(fresh && _latest) {
        self.canvas.imageSize=CGSizeMake(_latest->width,_latest->height);
        self.canvas.result=_result; self.canvas.showAim=_settings.aim;
        NSMutableArray<NSValue *> *holes=[NSMutableArray array];
        auto protect=[&](const ss::Patch &patch,ss::Point center,double scale,double padding) {
            if(!patch.ready) return;
            double w=patch.width*scale+2*padding,h=patch.height*scale+2*padding;
            [holes addObject:[NSValue valueWithCGRect:CGRectMake(center.x-w/2,center.y-h/2,w,h)]];
        };
        if(_result.ballFound) {
            double scale=_result.camera.scale();
            double padding=4+std::min(80.,ss::length(_result.velocity)*scale*.15);
            protect(_calibration.ball,_result.ball,scale,padding);
            protect(_calibration.left,_result.camera.apply(_calibration.left.original),scale,4);
            protect(_calibration.right,_result.camera.apply(_calibration.right.original),scale,4);
            if(_result.actorFound) protect(_calibration.actor,_result.actor,scale,8);
        }
        if(_calibration.timingReady()) {
            const auto &r=_calibration.meter;
            [holes addObject:[NSValue valueWithCGRect:CGRectMake(r.x-1,r.y-1,r.w+2,r.h+2)]];
        }
        self.canvas.exclusions=holes;
        self.canvas.caption=[NSString stringWithFormat:@"Estimativa 2D · velocidade modelo %.0f px/s",ss::length(_result.velocity)];
    } else {
        self.canvas.result={}; self.canvas.caption=@""; self.canvas.exclusions=@[];
    }
    [self.canvas setNeedsDisplay];
}
@end

static void (*SSOriginalSendEvent)(id,SEL,UIEvent *)=nullptr;
static void SSObserveEvent(id app,SEL command,UIEvent *event) {
    // Forward every event unchanged. No UITouch creation or private event APIs.
    SSOriginalSendEvent(app,command,event);
    if(event.type==UIEventTypeTouches) [[SSClient shared] observe:event];
}
extern "C" void SSAssistRegisterTimingAction(SSAssistTimingAction action,void *context) {
    if(NSThread.isMainThread) [[SSClient shared] registerAction:action context:context];
    else dispatch_sync(dispatch_get_main_queue(),^{ [[SSClient shared] registerAction:action context:context]; });
}
static void SSActivate(void) {
    static dispatch_once_t once;
    dispatch_once(&once,^{
        Method method=class_getInstanceMethod(UIApplication.class,@selector(sendEvent:));
        if(method) SSOriginalSendEvent=reinterpret_cast<decltype(SSOriginalSendEvent)>(method_setImplementation(method,(IMP)SSObserveEvent));
        [[SSClient shared] attach];
    });
}
__attribute__((constructor)) static void SSInstall(void) {
    dispatch_async(dispatch_get_main_queue(),^{
        @autoreleasepool {
            if(!SSAllowedHost()) return;
            [NSNotificationCenter.defaultCenter addObserverForName:UIApplicationDidBecomeActiveNotification
                object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
                    (void)note; SSActivate();
                }];
            if(UIApplication.sharedApplication.applicationState==UIApplicationStateActive) SSActivate();
        }
    });
}
