#import <Foundation/Foundation.h>

// A marked-text backspace edits only the marked string; it must not commit an
// empty replacement over the underlying committed selection. UTF-16 offsets are
// used here, and the guarded Rust editor validates its grapheme boundaries too.
static BOOL FusumaMarkedBackspaceRange(NSString *marked, NSRange selection, NSRange *deleted) {
    if (!marked || !deleted || selection.location > marked.length ||
        selection.length > marked.length - selection.location) return NO;
    if (selection.length != 0) { *deleted = selection; return YES; }
    if (selection.location == 0) { *deleted = NSMakeRange(0, 0); return YES; }
    NSRange previous = [marked rangeOfComposedCharacterSequenceAtIndex:selection.location - 1];
    if (NSMaxRange(previous) != selection.location) return NO;
    *deleted = previous;
    return YES;
}
