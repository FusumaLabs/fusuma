// Included by main.m after the Host declaration. All calls run on UIKit's main thread.
typedef struct {
    uint32_t node, role, flags;
    int32_t x, y;
    uint32_t width, height;
    const uint8_t *label; size_t label_len;
    const uint8_t *value; size_t value_len;
} FusumaAccessibleItem;
extern void fusuma_ios_accessibility_visit(const Host *, void *, void (*)(void *, const FusumaAccessibleItem *));
extern bool fusuma_ios_accessibility_action(Host *, uint32_t, uint8_t);

@interface FusumaAccessibleElement : UIAccessibilityElement
@property(nonatomic, assign) Host *host;
@property(nonatomic, assign) uint32_t node;
@end
@implementation FusumaAccessibleElement
- (BOOL)accessibilityActivate { return fusuma_ios_accessibility_action(self.host, self.node, 0); }
- (void)accessibilityElementDidBecomeFocused { (void)fusuma_ios_accessibility_action(self.host, self.node, 1); }
- (void)accessibilityIncrement { (void)fusuma_ios_accessibility_action(self.host, self.node, 2); }
- (void)accessibilityDecrement { (void)fusuma_ios_accessibility_action(self.host, self.node, 3); }
@end

@interface FusumaAccessibility : NSObject
- (instancetype)initWithView:(UIView *)view host:(Host *)host;
- (void)refreshWithScale:(CGFloat)scale;
- (void)invalidate;
@end
@implementation FusumaAccessibility {
    __weak UIView *_view;
    Host *_host;
    NSMutableDictionary<NSNumber *, FusumaAccessibleElement *> *_elements;
    NSMutableArray<FusumaAccessibleElement *> *_ordered;
    CGFloat _scale;
}
- (instancetype)initWithView:(UIView *)view host:(Host *)host {
    if ((self = [super init])) { _view = view; _host = host; _elements = [NSMutableDictionary new]; }
    return self;
}
- (void)invalidate {
    for (FusumaAccessibleElement *element in _elements.allValues) element.host = NULL;
    _host = NULL;
    _view.accessibilityElements = nil;
    [_elements removeAllObjects];
}
- (void)accept:(const FusumaAccessibleItem *)item {
    NSNumber *key = @(item->node);
    FusumaAccessibleElement *element = _elements[key];
    if (!element) {
        element = [[FusumaAccessibleElement alloc] initWithAccessibilityContainer:_view];
        element.node = item->node;
        _elements[key] = element;
    }
    element.host = _host;
    element.accessibilityLabel = [[NSString alloc] initWithBytes:item->label length:item->label_len encoding:NSUTF8StringEncoding];
    element.accessibilityValue = item->value_len ? [[NSString alloc] initWithBytes:item->value length:item->value_len encoding:NSUTF8StringEncoding] : nil;
    UIAccessibilityTraits traits = UIAccessibilityTraitNone;
    switch (item->role) {
        case 1: case 2: case 3: traits |= UIAccessibilityTraitButton; break;
        case 5: traits |= UIAccessibilityTraitHeader; break;
        case 6: traits |= UIAccessibilityTraitAdjustable; break;
        case 7: traits |= UIAccessibilityTraitImage; break;
        case 8: traits |= UIAccessibilityTraitStaticText; break;
        default: break;
    }
    if (item->flags & 1) traits |= UIAccessibilityTraitNotEnabled;
    if (item->flags & 4) traits |= UIAccessibilityTraitSelected;
    element.accessibilityTraits = traits;
    element.accessibilityFrameInContainerSpace = CGRectMake(item->x / _scale, item->y / _scale, item->width / _scale, item->height / _scale);
    [_ordered addObject:element];
}
static void fusumaAccessibilityAccept(void *context, const FusumaAccessibleItem *item) {
    [(__bridge FusumaAccessibility *)context accept:item];
}
- (void)refreshWithScale:(CGFloat)scale {
    if (!_view || !_host || scale <= 0) return;
    _scale = scale;
    _ordered = [NSMutableArray new];
    fusuma_ios_accessibility_visit(_host, (__bridge void *)self, fusumaAccessibilityAccept);
    NSSet *alive = [NSSet setWithArray:[_ordered valueForKey:@"node"]];
    for (NSNumber *key in _elements.allKeys) {
        if (![alive containsObject:key]) { _elements[key].host = NULL; [_elements removeObjectForKey:key]; }
    }
    _view.isAccessibilityElement = NO;
    _view.accessibilityElements = [_ordered copy];
}
@end
