#import <UIKit/UIKit.h>
#import <QuartzCore/QuartzCore.h>
#include <stdbool.h>
#include <stdint.h>

typedef struct Host Host;
extern Host *fusuma_ios_new(void);
extern void fusuma_ios_free(Host *host);
extern void fusuma_ios_display(Host *host, float width, float height, float scale, float top, float right, float bottom, float left, float keyboard);
extern void fusuma_ios_touch(Host *host, uint8_t phase, float x, float y);
extern void fusuma_ios_text(Host *host, const char *text);
extern void fusuma_ios_backspace(Host *host);
extern uint8_t fusuma_ios_keyboard(Host *host, bool firstResponder);
extern bool fusuma_ios_has_text(const Host *host);
extern bool fusuma_ios_frame(Host *host, uint32_t dt);
extern const uint32_t *fusuma_ios_pixels(const Host *host, uint32_t width, uint32_t height);

#import "accessibility.m"
#import "text_input.m"
#import "keyboard_inset.h"

@interface GalleryView : UIView
@end

@implementation GalleryView {
    Host *_host;
    FusumaAccessibility *_accessibility;
    FusumaTextInput *_textInput;
    CADisplayLink *_link;
    UIImage *_image;
    UITouch *_activeTouch;
    CGFloat _keyboardHeight;
    CGRect _keyboardScreenRect;
    BOOL _hasKeyboardFrame;
    CFTimeInterval _lastTime;
}
- (instancetype)initWithFrame:(CGRect)frame {
    if ((self = [super initWithFrame:frame])) {
        _host = fusuma_ios_new();
        _accessibility = [[FusumaAccessibility alloc] initWithView:self host:_host];
        _textInput = [[FusumaTextInput alloc] initWithHost:_host];
        [self addSubview:_textInput];
        self.opaque = YES;
        self.backgroundColor = UIColor.blackColor;
        self.multipleTouchEnabled = NO;
        [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(keyboardChanged:) name:UIKeyboardWillChangeFrameNotification object:nil];
        [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(resignActive:) name:UIApplicationWillResignActiveNotification object:nil];
        [[NSNotificationCenter defaultCenter] addObserver:self selector:@selector(becomeActive:) name:UIApplicationDidBecomeActiveNotification object:nil];
    }
    return self;
}
- (void)dealloc {
    [_link invalidate];
    [[NSNotificationCenter defaultCenter] removeObserver:self];
    [_accessibility invalidate];
    [_textInput invalidate];
    fusuma_ios_free(_host);
}
- (void)didMoveToWindow {
    [super didMoveToWindow];
    if (!self.window) {
        [_link invalidate];
        _link = nil;
        _lastTime = 0;
        _hasKeyboardFrame = NO;
        _keyboardHeight = 0;
    } else if (!_link) {
        _link = [CADisplayLink displayLinkWithTarget:self selector:@selector(tick:)];
        _link.preferredFramesPerSecond = 30;
        [_link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    }
    if (self.window) [self syncDisplay];
}
- (void)resignActive:(NSNotification *)note { (void)note; _link.paused = YES; _lastTime = 0; }
- (void)becomeActive:(NSNotification *)note { (void)note; _lastTime = 0; _link.paused = NO; }
- (void)keyboardChanged:(NSNotification *)note {
    NSValue *frame = note.userInfo[UIKeyboardFrameEndUserInfoKey];
    _hasKeyboardFrame = frame != nil;
    _keyboardScreenRect = frame ? frame.CGRectValue : CGRectNull;
    [self syncDisplay];
}
- (void)layoutSubviews { [super layoutSubviews]; _textInput.frame = self.bounds; [self syncDisplay]; }
- (void)safeAreaInsetsDidChange { [super safeAreaInsetsDidChange]; [self syncDisplay]; }
- (void)syncDisplay {
    UIWindow *window = self.window;
    _keyboardHeight = window && _hasKeyboardFrame
        ? FusumaKeyboardBottomInset(self.bounds, [self convertRect:_keyboardScreenRect fromCoordinateSpace:window.screen.coordinateSpace])
        : 0;
    CGFloat scale = window.screen.scale ?: UIScreen.mainScreen.scale;
    UIEdgeInsets i = self.safeAreaInsets;
    fusuma_ios_display(_host, self.bounds.size.width, self.bounds.size.height, scale, i.top, i.right, i.bottom, i.left, _keyboardHeight);
}
- (void)tick:(CADisplayLink *)link {
    if (!self.window || self.bounds.size.width <= 0 || self.bounds.size.height <= 0) return;
    CGFloat scale = self.window.screen.scale;
    uint32_t dt = _lastTime == 0 ? 0 : (uint32_t)MIN((link.timestamp - _lastTime) * 1000, 100);
    _lastTime = link.timestamp;
    uint8_t change = fusuma_ios_keyboard(_host, _textInput.isFirstResponder);
    if (change == 1) [_textInput becomeFirstResponder];
    else if (change == 2) [_textInput resignFirstResponder];
    BOOL painted = fusuma_ios_frame(_host, dt);
    [_textInput syncFromHost];
    if (!painted) return;
    [_accessibility refreshWithScale:scale];
    size_t width = (size_t)llround(self.bounds.size.width * scale);
    size_t height = (size_t)llround(self.bounds.size.height * scale);
    const uint32_t *pixels = fusuma_ios_pixels(_host, (uint32_t)width, (uint32_t)height);
    if (!pixels || !width || !height) return;
    CFDataRef bytes = CFDataCreate(NULL, (const UInt8 *)pixels, (CFIndex)(width * height * 4));
    CGDataProviderRef provider = CGDataProviderCreateWithCFData(bytes);
    CGColorSpaceRef colors = CGColorSpaceCreateDeviceRGB();
    CGImageRef image = CGImageCreate(width, height, 8, 32, width * 4, colors, kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst, provider, NULL, false, kCGRenderingIntentDefault);
    if (image) { _image = [UIImage imageWithCGImage:image scale:scale orientation:UIImageOrientationUp]; CGImageRelease(image); [self setNeedsDisplay]; }
    CGColorSpaceRelease(colors);
    CGDataProviderRelease(provider);
    CFRelease(bytes);
}
- (void)drawRect:(CGRect)rect { (void)rect; [_image drawInRect:self.bounds]; }
- (void)sendTouch:(UITouch *)touch phase:(uint8_t)phase {
    CGPoint p = [touch locationInView:self];
    CGFloat scale = self.window.screen.scale;
    fusuma_ios_touch(_host, phase, p.x * scale, p.y * scale);
}
- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event;
    if (!_activeTouch) { _activeTouch = touches.anyObject; [self sendTouch:_activeTouch phase:0]; }
}
- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event; if (_activeTouch && [touches containsObject:_activeTouch]) [self sendTouch:_activeTouch phase:1];
}
- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event; if (_activeTouch && [touches containsObject:_activeTouch]) { [self sendTouch:_activeTouch phase:3]; _activeTouch = nil; }
}
- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    (void)event; if (_activeTouch && [touches containsObject:_activeTouch]) { [self sendTouch:_activeTouch phase:4]; _activeTouch = nil; }
}
@end

@interface GallerySceneDelegate : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow *window;
@end
@implementation GallerySceneDelegate
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    (void)session; (void)options;
    if (![scene isKindOfClass:UIWindowScene.class]) return;
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    UIViewController *controller = [UIViewController new];
    controller.view = [[GalleryView alloc] initWithFrame:((UIWindowScene *)scene).coordinateSpace.bounds];
    self.window.rootViewController = controller;
    [self.window makeKeyAndVisible];
}
@end
@interface GalleryDelegate : UIResponder <UIApplicationDelegate>
@end
@implementation GalleryDelegate
@end
int main(int argc, char **argv) { @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(GalleryDelegate.class)); } }
