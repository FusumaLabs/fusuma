// Pure geometry fixture for the actual host helper; no UIKit keyboard is shown.
#import "../ios/keyboard_inset.h"
#include <assert.h>
#include <math.h>

int main(void) {
    CGRect bounds = CGRectMake(10, 20, 390, 844);
    assert(FusumaKeyboardBottomInset(bounds, CGRectMake(10, 564, 390, 300)) == 300);
    assert(FusumaKeyboardBottomInset(bounds, CGRectMake(0, 564, 420, 400)) == 300);
    assert(FusumaKeyboardBottomInset(bounds, CGRectMake(50, 300, 240, 200)) == 0);
    assert(FusumaKeyboardBottomInset(bounds, CGRectMake(50, 564, 240, 300)) == 0);
    assert(FusumaKeyboardBottomInset(bounds, CGRectMake(10, 864, 390, 300)) == 0);
    assert(FusumaKeyboardBottomInset(bounds, CGRectNull) == 0);
    assert(FusumaKeyboardBottomInset(bounds, CGRectMake(NAN, 1, 200, 300)) == 0);
    // Landscape / split-screen bounds need not start at the origin.
    CGRect landscape = CGRectMake(15, 25, 800, 360);
    assert(FusumaKeyboardBottomInset(landscape, CGRectMake(0, 265, 900, 200)) == 120);
    assert(FusumaKeyboardBottomInset(CGRectZero, CGRectMake(0, 0, 1, 1)) == 0);
    return 0;
}
