#import <CoreGraphics/CoreGraphics.h>
#include <math.h>

// A scalar bottom inset can only represent a full-width bottom obstruction.
// A floating or partial-width keyboard needs separate rectangle avoidance; do
// not turn it into a fictitious full-width bottom inset.
static CGFloat FusumaKeyboardBottomInset(CGRect bounds, CGRect keyboard) {
    if (CGRectIsNull(bounds) || CGRectIsInfinite(bounds) || CGRectIsEmpty(bounds) ||
        CGRectIsNull(keyboard) || CGRectIsInfinite(keyboard) || CGRectIsEmpty(keyboard) ||
        !isfinite(bounds.origin.x) || !isfinite(bounds.origin.y) ||
        !isfinite(bounds.size.width) || !isfinite(bounds.size.height) ||
        !isfinite(keyboard.origin.x) || !isfinite(keyboard.origin.y) ||
        !isfinite(keyboard.size.width) || !isfinite(keyboard.size.height)) return 0;
    CGRect overlap = CGRectIntersection(bounds, keyboard);
    if (CGRectIsNull(overlap) || CGRectIsEmpty(overlap) ||
        CGRectGetMinX(overlap) > CGRectGetMinX(bounds) ||
        CGRectGetMaxX(overlap) < CGRectGetMaxX(bounds) ||
        CGRectGetMaxY(overlap) < CGRectGetMaxY(bounds)) return 0;
    return CGRectGetHeight(overlap);
}
