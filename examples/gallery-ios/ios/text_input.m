// UIKit's positions retain a point-in-time guarded Rust document. No raw Rust
// text pointer survives a call, and stale positions never edit a newer focus.
#import <UIKit/UIKit.h>
#include <stdbool.h>
#include <stdint.h>
#include <sys/types.h>
#include <math.h>
#include <string.h>

static const char *FusumaUTF8(NSString *text) {
    const char *bytes = text.UTF8String;
    if (!bytes || strlen(bytes) != [text lengthOfBytesUsingEncoding:NSUTF8StringEncoding]) return NULL;
    return bytes;
}

#import "marked_backspace.h"
typedef struct Host Host;
typedef struct Document Document;
typedef struct { int32_t x, y; uint32_t w, h; } FusumaRect;
extern Document *fusuma_ios_document(const Host *);
extern void fusuma_ios_document_free(Document *);
extern bool fusuma_ios_document_matches(const Host *, const Document *);
extern const uint8_t *fusuma_ios_document_bytes(const Document *, size_t *);
extern bool fusuma_ios_document_selection(const Document *, size_t *, size_t *);
extern bool fusuma_ios_document_marked(const Document *, size_t *, size_t *);
extern bool fusuma_ios_document_select(Host *, const Document *, size_t, size_t);
extern bool fusuma_ios_document_replace(Host *, const Document *, size_t, size_t, const char *);
extern bool fusuma_ios_document_preedit(Host *, const Document *, const char *, size_t, size_t);
extern bool fusuma_ios_document_caret(const Host *, const Document *, size_t, FusumaRect *);
extern ssize_t fusuma_ios_document_rects(const Host *, const Document *, size_t, size_t, FusumaRect *, size_t);
extern bool fusuma_ios_document_hit(const Host *, const Document *, int32_t, int32_t, size_t *);

@interface FusumaDocument : NSObject
@property(nonatomic, readonly) Document *raw;
@property(nonatomic, readonly) NSString *text;
- (instancetype)initWithHost:(Host *)host;
@end
@implementation FusumaDocument
- (instancetype)initWithHost:(Host *)host {
    if (!(self = [super init])) return nil;
    _raw = fusuma_ios_document(host);
    if (!_raw) return nil;
    size_t len = 0;
    const uint8_t *data = fusuma_ios_document_bytes(_raw, &len);
    _text = [[NSString alloc] initWithBytes:data length:len encoding:NSUTF8StringEncoding];
    if (!_text) return nil;
    return self;
}
- (void)dealloc { if (_raw) fusuma_ios_document_free(_raw); }
@end

@interface FusumaPosition : UITextPosition
@property(nonatomic, strong) FusumaDocument *document;
@property(nonatomic) NSUInteger offset;
@end
@implementation FusumaPosition @end
@interface FusumaRange : UITextRange
@property(nonatomic, strong) FusumaPosition *first;
@property(nonatomic, strong) FusumaPosition *last;
@end
@implementation FusumaRange
- (UITextPosition *)start { return _first; }
- (UITextPosition *)end { return _last; }
- (BOOL)isEmpty { return _first.offset == _last.offset; }
@end
@interface FusumaSelectionRect : UITextSelectionRect
@property(nonatomic) CGRect value;
@end
@implementation FusumaSelectionRect
- (CGRect)rect { return _value; }
- (NSWritingDirection)writingDirection { return NSWritingDirectionNatural; }
- (BOOL)containsStart { return NO; }
- (BOOL)containsEnd { return NO; }
- (BOOL)isVertical { return NO; }
@end

@interface FusumaTextInput : UIView <UITextInput>
- (instancetype)initWithHost:(Host *)host;
- (void)invalidate;
- (void)syncFromHost;
@end
@implementation FusumaTextInput {
    Host *_host;
    FusumaDocument *_document;
    UITextInputStringTokenizer *_tokenizer;
    __weak id<UITextInputDelegate> _inputDelegate;
    NSDictionary *_markedTextStyle;
    BOOL _syncing;
}
@synthesize inputDelegate = _inputDelegate;
@synthesize markedTextStyle = _markedTextStyle;
- (instancetype)initWithHost:(Host *)host {
    if ((self = [super initWithFrame:CGRectZero])) {
        _host = host;
        self.isAccessibilityElement = NO;
        _tokenizer = [[UITextInputStringTokenizer alloc] initWithTextInput:self];
    }
    return self;
}
- (void)invalidate { _host = NULL; _document = nil; }
- (UIView *)hitTest:(CGPoint)point withEvent:(UIEvent *)event { (void)point; (void)event; return nil; }
- (BOOL)canBecomeFirstResponder { return _host != NULL; }
- (id<UITextInputTokenizer>)tokenizer { return _tokenizer; }
- (void)syncFromHost {
    if (_syncing || (_document && fusuma_ios_document_matches(_host, _document.raw))) return;
    _syncing = YES;
    FusumaDocument *next = [[FusumaDocument alloc] initWithHost:_host];
    if (!_document && !next) { _syncing = NO; return; }
    [_inputDelegate selectionWillChange:self];
    [_inputDelegate textWillChange:self];
    _document = next;
    [_inputDelegate textDidChange:self];
    [_inputDelegate selectionDidChange:self];
    _syncing = NO;
}
- (FusumaDocument *)current { [self syncFromHost]; return _document; }
- (BOOL)valid:(FusumaPosition *)position {
    return [position isKindOfClass:FusumaPosition.class] && position.document && _host &&
        fusuma_ios_document_matches(_host, position.document.raw) && position.offset <= position.document.text.length &&
        !(position.offset > 0 && position.offset < position.document.text.length &&
          CFStringIsSurrogateHighCharacter([position.document.text characterAtIndex:position.offset-1]) &&
          CFStringIsSurrogateLowCharacter([position.document.text characterAtIndex:position.offset]));
}
- (FusumaPosition *)position:(NSUInteger)offset document:(FusumaDocument *)document {
    if (!document || offset > document.text.length) return nil;
    FusumaPosition *p = [FusumaPosition new]; p.document = document; p.offset = offset;
    return [self valid:p] ? p : nil;
}
- (FusumaRange *)range:(NSUInteger)start end:(NSUInteger)end document:(FusumaDocument *)doc {
    if (start > end) return nil;
    FusumaPosition *a = [self position:start document:doc], *b = [self position:end document:doc];
    if (!a || !b) return nil;
    FusumaRange *r = [FusumaRange new]; r.first = a; r.last = b; return r;
}
- (BOOL)validRange:(FusumaRange *)range {
    return [range isKindOfClass:FusumaRange.class] && [self valid:range.first] && [self valid:range.last] &&
        range.first.document == range.last.document && range.first.offset <= range.last.offset;
}
- (void)resync { _document = nil; [self syncFromHost]; if (self.isFirstResponder) [self reloadInputViews]; }
- (void)edit:(BOOL (^)(void))operation {
    if (_syncing || !_host) { [self resync]; return; }
    _syncing = YES;
    [_inputDelegate selectionWillChange:self];
    [_inputDelegate textWillChange:self];
    BOOL ok = operation();
    _document = [[FusumaDocument alloc] initWithHost:_host];
    [_inputDelegate textDidChange:self];
    [_inputDelegate selectionDidChange:self];
    _syncing = NO;
    if (!ok && self.isFirstResponder) [self reloadInputViews];
}
- (BOOL)hasText { return self.current.text.length != 0; }
- (void)insertText:(NSString *)text {
    FusumaRange *r = (FusumaRange *)self.selectedTextRange;
    FusumaDocument *d = r.first.document;
    size_t start, end;
    if (d && fusuma_ios_document_marked(d.raw, &start, &end)) r = [self range:start end:end document:d];
    [self replaceRange:r withText:text];
}
- (void)deleteBackward {
    FusumaRange *r = (FusumaRange *)self.selectedTextRange;
    if (![self validRange:r]) { [self resync]; return; }
    size_t markedStart, markedEnd;
    FusumaDocument *d = r.first.document;
    if (fusuma_ios_document_marked(d.raw, &markedStart, &markedEnd)) {
        if (markedEnd < markedStart || markedEnd > d.text.length ||
            r.first.offset < markedStart || r.last.offset > markedEnd) { [self resync]; return; }
        NSString *marked = [d.text substringWithRange:NSMakeRange(markedStart, markedEnd - markedStart)];
        NSRange selected = NSMakeRange(r.first.offset - markedStart, r.last.offset - r.first.offset);
        NSRange deleted;
        if (!FusumaMarkedBackspaceRange(marked, selected, &deleted)) { [self resync]; return; }
        if (deleted.length == 0) return;
        NSString *next = [marked stringByReplacingCharactersInRange:deleted withString:@""];
        [self setMarkedText:next selectedRange:NSMakeRange(deleted.location, 0)];
        return;
    }
    if (r.empty && r.first.offset > 0) {
        NSRange character = [r.first.document.text rangeOfComposedCharacterSequenceAtIndex:r.first.offset - 1];
        r = [self range:character.location end:r.first.offset document:r.first.document];
    }
    if (r.empty) return;
    [self replaceRange:r withText:@""];
}
- (NSString *)textInRange:(UITextRange *)range {
    FusumaRange *r = (FusumaRange *)range;
    if (![self validRange:r]) { [self resync]; return nil; }
    return [r.first.document.text substringWithRange:NSMakeRange(r.first.offset, r.last.offset-r.first.offset)];
}
- (void)replaceRange:(UITextRange *)range withText:(NSString *)text {
    FusumaRange *r = (FusumaRange *)range;
    const char *bytes = text ? FusumaUTF8(text) : NULL;
    if (![self validRange:r] || !bytes) { [self resync]; return; }
    [self edit:^{ return fusuma_ios_document_replace(self->_host, r.first.document.raw, r.first.offset, r.last.offset, bytes); }];
}
- (UITextRange *)selectedTextRange {
    FusumaDocument *d = self.current; size_t a, b;
    if (!d || !fusuma_ios_document_selection(d.raw, &a, &b)) return nil;
    return [self range:MIN(a,b) end:MAX(a,b) document:d];
}
- (void)setSelectedTextRange:(UITextRange *)range {
    FusumaRange *r = (FusumaRange *)range;
    if (![self validRange:r]) { [self resync]; return; }
    [self edit:^{ return fusuma_ios_document_select(self->_host, r.first.document.raw, r.last.offset, r.first.offset); }];
}
- (UITextRange *)markedTextRange {
    FusumaDocument *d = self.current; size_t a, b;
    if (!d || !fusuma_ios_document_marked(d.raw, &a, &b)) return nil;
    return [self range:a end:b document:d];
}
- (void)setMarkedText:(NSString *)text selectedRange:(NSRange)selected {
    FusumaDocument *d = self.current;
    text = text ?: @"";
    const char *bytes = FusumaUTF8(text);
    if (!d || selected.location > text.length || selected.length > text.length-selected.location || !bytes) { [self resync]; return; }
    [self edit:^{ return fusuma_ios_document_preedit(self->_host, d.raw, bytes, selected.location+selected.length, selected.location); }];
}
- (void)unmarkText {
    FusumaRange *r = (FusumaRange *)self.markedTextRange;
    if (!r) return;
    NSString *marked = [self textInRange:r];
    if (!marked) { [self resync]; return; }
    [self replaceRange:r withText:marked];
}
- (UITextPosition *)beginningOfDocument { FusumaDocument *d = self.current; return [self position:0 document:d]; }
- (UITextPosition *)endOfDocument { FusumaDocument *d = self.current; return [self position:d.text.length document:d]; }
- (UITextRange *)textRangeFromPosition:(UITextPosition *)from toPosition:(UITextPosition *)to {
    FusumaPosition *a = (FusumaPosition *)from, *b = (FusumaPosition *)to;
    if (![self valid:a] || ![self valid:b] || a.document != b.document) return nil;
    return [self range:MIN(a.offset,b.offset) end:MAX(a.offset,b.offset) document:a.document];
}
- (UITextPosition *)positionFromPosition:(UITextPosition *)position offset:(NSInteger)offset {
    FusumaPosition *p = (FusumaPosition *)position;
    if (![self valid:p] || offset == NSIntegerMin || (offset < 0 && (NSUInteger)(-offset) > p.offset) || (offset > 0 && (NSUInteger)offset > p.document.text.length-p.offset)) return nil;
    return [self position:offset < 0 ? p.offset-(NSUInteger)(-offset) : p.offset+(NSUInteger)offset document:p.document];
}
- (UITextPosition *)positionFromPosition:(UITextPosition *)position inDirection:(UITextLayoutDirection)direction offset:(NSInteger)offset {
    (void)direction;
    if (offset == 0 && [self valid:(FusumaPosition *)position]) return position;
    return nil; // Logical offsets cannot stand in for visual bidi navigation.
}
- (NSComparisonResult)comparePosition:(UITextPosition *)position toPosition:(UITextPosition *)other {
    FusumaPosition *a=(FusumaPosition *)position, *b=(FusumaPosition *)other;
    if (![self valid:a] || ![self valid:b] || a.document != b.document) { [self resync]; return NSOrderedSame; }
    return a.offset < b.offset ? NSOrderedAscending : (a.offset > b.offset ? NSOrderedDescending : NSOrderedSame);
}
- (NSInteger)offsetFromPosition:(UITextPosition *)from toPosition:(UITextPosition *)to {
    FusumaPosition *a=(FusumaPosition *)from, *b=(FusumaPosition *)to;
    if (![self valid:a] || ![self valid:b] || a.document != b.document) { [self resync]; return 0; }
    return (NSInteger)b.offset-(NSInteger)a.offset;
}
- (UITextPosition *)positionWithinRange:(UITextRange *)range farthestInDirection:(UITextLayoutDirection)direction {
    (void)direction;
    FusumaRange *r=(FusumaRange *)range; if (![self validRange:r]) return nil;
    return r.empty ? r.first : nil; // No visual ordering without the bidi layout.
}
- (UITextRange *)characterRangeByExtendingPosition:(UITextPosition *)position inDirection:(UITextLayoutDirection)direction {
    (void)position; (void)direction;
    return nil; // A logical adjacent grapheme may not be the visual neighbor.
}
- (NSWritingDirection)baseWritingDirectionForPosition:(UITextPosition *)position inDirection:(UITextStorageDirection)direction { (void)position; (void)direction; return NSWritingDirectionNatural; }
- (void)setBaseWritingDirection:(NSWritingDirection)direction forRange:(UITextRange *)range { (void)direction; (void)range; [self resync]; }
- (CGRect)rect:(FusumaRect)r {
    CGFloat scale = self.window.screen.scale; if (!(scale > 0)) return CGRectNull;
    return CGRectMake(r.x/scale, r.y/scale, r.w/scale, r.h/scale);
}
- (CGRect)caretRectForPosition:(UITextPosition *)position {
    FusumaPosition *p=(FusumaPosition *)position; FusumaRect r;
    if (![self valid:p] || !fusuma_ios_document_caret(_host,p.document.raw,p.offset,&r)) return CGRectNull;
    return [self rect:r];
}
- (NSArray<UITextSelectionRect *> *)selectionRectsForRange:(UITextRange *)range {
    FusumaRange *r=(FusumaRange *)range; if (![self validRange:r]) return @[];
    FusumaRect rects[4]; ssize_t count=fusuma_ios_document_rects(_host,r.first.document.raw,r.first.offset,r.last.offset,rects,4);
    if (count < 0) return @[];
    NSMutableArray *out=[NSMutableArray arrayWithCapacity:(NSUInteger)count];
    for (ssize_t i=0;i<count;i++) { FusumaSelectionRect *s=[FusumaSelectionRect new]; s.value=[self rect:rects[i]]; [out addObject:s]; }
    return out;
}
- (CGRect)firstRectForRange:(UITextRange *)range {
    FusumaRange *r=(FusumaRange *)range; if (![self validRange:r]) return CGRectNull;
    if (r.empty) return [self caretRectForPosition:r.first];
    UITextSelectionRect *first = [self selectionRectsForRange:range].firstObject;
    return first ? first.rect : CGRectNull;
}
- (UITextPosition *)closestPositionToPoint:(CGPoint)point {
    FusumaDocument *d=self.current; CGFloat scale=self.window.screen.scale; size_t offset;
    double x=point.x*scale,y=point.y*scale;
    if (!d || !(scale > 0) || !isfinite(x) || !isfinite(y) || x < INT32_MIN || x > INT32_MAX || y < INT32_MIN || y > INT32_MAX || !fusuma_ios_document_hit(_host,d.raw,(int32_t)llround(x),(int32_t)llround(y),&offset)) return nil;
    return [self position:offset document:d];
}
- (UITextPosition *)closestPositionToPoint:(CGPoint)point withinRange:(UITextRange *)range {
    FusumaRange *r=(FusumaRange *)range; FusumaPosition *p=(FusumaPosition *)[self closestPositionToPoint:point];
    if (![self validRange:r] || !p || p.document != r.first.document || p.offset < r.first.offset || p.offset > r.last.offset) return nil;
    return p;
}
- (UITextRange *)characterRangeAtPoint:(CGPoint)point {
    (void)point;
    return nil; // Nearest caret does not identify a unique visual character.
}
@end
