// Standalone Foundation fixture. This tests the same helper used by UITextInput;
// it does not simulate UIKit or an actual input method.
#import "../ios/marked_backspace.h"
#include <assert.h>

int main(void) {
    @autoreleasepool {
        NSRange deletion = NSMakeRange(NSNotFound, NSNotFound);
        NSString *marked = @"a\U0001F600e\u0301";
        assert(FusumaMarkedBackspaceRange(marked, NSMakeRange(5, 0), &deletion));
        assert(NSEqualRanges(deletion, NSMakeRange(3, 2))); // combining mark stays with e
        assert(FusumaMarkedBackspaceRange(marked, NSMakeRange(3, 0), &deletion));
        assert(NSEqualRanges(deletion, NSMakeRange(1, 2))); // whole surrogate pair
        assert(FusumaMarkedBackspaceRange(marked, NSMakeRange(1, 2), &deletion));
        assert(NSEqualRanges(deletion, NSMakeRange(1, 2))); // selected marked text
        assert(FusumaMarkedBackspaceRange(marked, NSMakeRange(0, 0), &deletion));
        assert(NSEqualRanges(deletion, NSMakeRange(0, 0))); // never delete committed prefix
        assert(!FusumaMarkedBackspaceRange(marked, NSMakeRange(2, 0), &deletion));
        assert(!FusumaMarkedBackspaceRange(marked, NSMakeRange(4, 0), &deletion));
        assert(!FusumaMarkedBackspaceRange(marked, NSMakeRange(5, 1), &deletion));
        assert(!FusumaMarkedBackspaceRange(marked, NSMakeRange(NSNotFound, 2), &deletion));
        assert(!FusumaMarkedBackspaceRange(nil, NSMakeRange(0, 0), &deletion));
        assert(!FusumaMarkedBackspaceRange(marked, NSMakeRange(0, 0), NULL));
    }
    return 0;
}
